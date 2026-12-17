//! Bitbucket Cloud (REST 2.0). Token accounts use HTTP Basic with the Atlassian e-mail and an API
//! token; OAuth accounts use a Bearer access token.

use base64::Engine as _;
use serde_json::{Value, json};

use super::hosting::HostingInfo;
use super::oauth_authcode;
use super::oauth_config;
use super::pullrequest::{self, NewPullRequest, PrFilter, PrState, PrUser, PullRequest};
use super::{
    Account, ApiRequest, AuthKind, Listing, Namespace, NamespaceKind, NewRepo, Provider,
    ProviderKind, RepoScope, RepoSort, RepoSummary, Secret, UserInfo, require, str_field,
    strip_userinfo,
};
use crate::error::{AppError, AppResult};
use crate::recent::now_secs;

/// Fixed user name Bitbucket expects with an API token on HTTPS git remotes.
pub const GIT_USERNAME: &str = "x-bitbucket-api-token-auth";

/// Fixed user name Bitbucket expects with an OAuth access token on HTTPS git remotes.
pub const OAUTH_GIT_USERNAME: &str = "x-token-auth";

pub struct Bitbucket;

/// Slug Bitbucket derives from a repository name: lowercase letters, digits, `-`, `_` and `.`.
fn repo_slug(name: &str) -> String {
    let mapped: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    mapped.trim_matches(['-', '.']).to_string()
}

impl Provider for Bitbucket {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Bitbucket
    }

    fn api_base(&self, _host: &str) -> String {
        "https://api.bitbucket.org/2.0".to_string()
    }

    fn auth_headers(&self, secret: &Secret) -> Vec<(String, String)> {
        if let Secret::OAuth { access_token, .. } = secret {
            return vec![("Authorization".into(), format!("Bearer {access_token}"))];
        }
        let user = secret.auth_user().unwrap_or_default();
        let raw = format!("{user}:{}", secret.token());
        let encoded = base64::engine::general_purpose::STANDARD.encode(raw);
        vec![("Authorization".into(), format!("Basic {encoded}"))]
    }

    fn user_path(&self) -> &'static str {
        "/user"
    }

    fn parse_user(&self, json: &Value) -> AppResult<UserInfo> {
        let username = str_field(json, "nickname")
            .or_else(|| str_field(json, "username"))
            .ok_or_else(|| AppError::Network("unexpected answer: missing user name".into()))?;
        Ok(UserInfo {
            display_name: str_field(json, "display_name").unwrap_or_else(|| username.clone()),
            avatar_url: json
                .pointer("/links/avatar/href")
                .and_then(Value::as_str)
                .map(str::to_string),
            username,
        })
    }

    fn server_search(&self) -> bool {
        true
    }

    fn repos_request(
        &self,
        user: &UserInfo,
        listing: &Listing,
        page: u32,
        per_page: u32,
    ) -> ApiRequest {
        let sort = match listing.sort {
            RepoSort::Updated => "-updated_on",
            RepoSort::Name => "name",
        };
        let mut q = vec![
            ("sort".to_string(), sort.to_string()),
            ("pagelen".into(), per_page.to_string()),
            ("page".into(), page.to_string()),
        ];
        let path = match listing.scope {
            RepoScope::Namespace { slug } => {
                format!("/repositories/{}", pullrequest::encode_segment(slug))
            }
            // The cross-workspace `/repositories` endpoint no longer exists: these scopes are
            // answered per workspace (see `workspace_role`). The personal workspace is only a
            // fallback for direct callers.
            RepoScope::All | RepoScope::Mine | RepoScope::Starred => {
                format!(
                    "/repositories/{}",
                    pullrequest::encode_segment(&user.username)
                )
            }
        };
        if !listing.query.is_empty() {
            let safe = listing.query.replace(['"', '\\'], "");
            q.push(("q".into(), format!("name ~ \"{safe}\"")));
        }
        ApiRequest { path, query: q }
    }

    fn repo_items<'a>(&self, json: &'a Value) -> AppResult<&'a [Value]> {
        json.get("values")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .ok_or_else(|| AppError::Network("unexpected answer: repositories".into()))
    }

    fn parse_repo(&self, r: &Value) -> AppResult<RepoSummary> {
        let full_name = require(r, "full_name")?;
        let clone = |kind: &str| {
            r.pointer("/links/clone")
                .and_then(Value::as_array)
                .and_then(|links| {
                    links
                        .iter()
                        .find(|l| l.get("name").and_then(Value::as_str) == Some(kind))
                })
                .and_then(|l| str_field(l, "href"))
        };
        Ok(RepoSummary {
            name: require(r, "name")?,
            owner: full_name.split('/').next().unwrap_or("").to_string(),
            full_name,
            description: str_field(r, "description"),
            private: r
                .get("is_private")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            clone_https: clone("https")
                .map(|u| strip_userinfo(&u))
                .ok_or_else(|| AppError::Network("repository without HTTPS URL".into()))?,
            clone_ssh: clone("ssh"),
            default_branch: r
                .pointer("/mainbranch/name")
                .and_then(Value::as_str)
                .map(str::to_string),
            updated_at: str_field(r, "updated_on"),
            web_url: r
                .pointer("/links/html/href")
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| AppError::Network("repository without web URL".into()))?,
            fork: r.get("parent").is_some_and(|p| !p.is_null()),
            archived: false,
            language: str_field(r, "language"),
            stars: None,
            topics: Vec::new(),
        })
    }

    fn supports_starred(&self) -> bool {
        false
    }

    fn namespaces_request(&self, page: u32, per_page: u32) -> ApiRequest {
        ApiRequest {
            path: "/user/workspaces".into(),
            query: vec![
                ("pagelen".into(), per_page.to_string()),
                ("page".into(), page.to_string()),
            ],
        }
    }

    fn workspace_role(&self, scope: &RepoScope) -> Option<&'static str> {
        match scope {
            RepoScope::All => Some("member"),
            RepoScope::Mine => Some("owner"),
            _ => None,
        }
    }

    /// Items are workspaces or wrappers with a nested `workspace` (the shape is not documented
    /// firmly); entries without a slug are skipped.
    fn parse_namespaces(&self, json: &Value) -> AppResult<Vec<Namespace>> {
        let items = json
            .get("values")
            .and_then(Value::as_array)
            .ok_or_else(|| AppError::Network("unexpected answer: workspaces".into()))?;
        Ok(items
            .iter()
            .filter_map(|entry| {
                let w = entry.get("workspace").unwrap_or(entry);
                let slug = str_field(w, "slug")?;
                Some(Namespace {
                    id: slug.clone(),
                    name: str_field(w, "name").unwrap_or_else(|| slug.clone()),
                    slug,
                    avatar_url: w
                        .pointer("/links/avatar/href")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    kind: NamespaceKind::Workspace,
                })
            })
            .collect())
    }

    fn create_request(&self, _user: &UserInfo, new: &NewRepo) -> AppResult<(String, Value)> {
        let ns = new.namespace.as_ref().ok_or_else(|| {
            AppError::Other("choose the Bitbucket workspace for the new repository".into())
        })?;
        let slug = repo_slug(&new.name);
        if slug.is_empty() {
            return Err(AppError::Other("the repository name is not valid".into()));
        }
        let mut body = json!({
            "scm": "git",
            "name": new.name.trim(),
            "description": new.description.as_deref().unwrap_or("").trim(),
            "is_private": new.private,
        });
        if let Some(key) = new.project_key.as_deref().map(str::trim)
            && !key.is_empty()
        {
            body["project"] = json!({ "key": key });
        }
        Ok((
            format!(
                "/repositories/{}/{}",
                pullrequest::encode_segment(&ns.slug),
                slug
            ),
            body,
        ))
    }

    fn create_scope(&self) -> &'static str {
        "the 'admin:repository:bitbucket' and 'write:repository:bitbucket' permissions"
    }

    fn has_more(&self, json: &Value, _returned: usize, _per_page: u32) -> bool {
        json.get("next").and_then(Value::as_str).is_some()
    }

    fn git_username(&self, account: &Account) -> String {
        match account.auth_kind {
            AuthKind::Oauth => OAUTH_GIT_USERNAME.to_string(),
            AuthKind::Token => GIT_USERNAME.to_string(),
        }
    }

    fn refresh_oauth(&self, account: &Account, secret: &Secret) -> AppResult<Option<Secret>> {
        let Some(cfg) = oauth_config::config_for(ProviderKind::Bitbucket, &account.host) else {
            return Ok(None);
        };
        oauth_authcode::refresh_secret(&oauth_authcode::ReqwestForm, &cfg, secret, now_secs())
            .map(Some)
    }

    fn token_url(&self, _host: &str) -> String {
        "https://id.atlassian.com/manage-profile/security/api-tokens".to_string()
    }

    fn pr_list_request(
        &self,
        repo: &HostingInfo,
        filter: PrFilter,
        page: u32,
        per_page: u32,
    ) -> ApiRequest {
        let states: &[&str] = match filter {
            PrFilter::Open => &["OPEN"],
            PrFilter::Closed => &["DECLINED", "SUPERSEDED"],
            PrFilter::Merged => &["MERGED"],
            PrFilter::All => &["OPEN", "MERGED", "DECLINED", "SUPERSEDED"],
        };
        let mut query: Vec<(&str, String)> =
            states.iter().map(|s| ("state", (*s).to_string())).collect();
        query.push(("sort", "-updated_on".into()));
        query.push(("pagelen", per_page.to_string()));
        query.push(("page", page.to_string()));
        pullrequest::request(format!("{}/pullrequests", self.repo_path(repo)), query)
    }

    fn pr_items<'a>(&self, json: &'a Value) -> AppResult<&'a [Value]> {
        json.get("values")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .ok_or_else(|| AppError::Network("unexpected answer: pull requests".into()))
    }

    fn pr_detail_path(&self, repo: &HostingInfo, number: u64) -> String {
        format!("{}/pullrequests/{number}", self.repo_path(repo))
    }

    fn pr_create_request(&self, repo: &HostingInfo, new: &NewPullRequest) -> (String, Value) {
        (
            format!("{}/pullrequests", self.repo_path(repo)),
            json!({
                "title": new.title.trim(),
                "description": new.body,
                "draft": new.draft,
                "source": {"branch": {"name": new.source}},
                "destination": {"branch": {"name": new.target}},
            }),
        )
    }

    fn parse_pr(&self, json: &Value) -> AppResult<PullRequest> {
        let number = json
            .get("id")
            .and_then(Value::as_u64)
            .ok_or_else(|| AppError::Network("unexpected answer: missing field 'id'".into()))?;
        let state = match str_field(json, "state").as_deref() {
            Some("MERGED") => PrState::Merged,
            Some("DECLINED" | "SUPERSEDED") => PrState::Closed,
            _ => PrState::Open,
        };
        let pointer = |p: &str| json.pointer(p).and_then(Value::as_str).map(str::to_string);
        let source_repo = pointer("/source/repository/full_name");
        let target_repo = pointer("/destination/repository/full_name");
        let author = json.get("author").and_then(|u| {
            let display_name = str_field(u, "display_name");
            let username = str_field(u, "nickname").or_else(|| display_name.clone())?;
            Some(PrUser {
                display_name: display_name.unwrap_or_else(|| username.clone()),
                avatar_url: u
                    .pointer("/links/avatar/href")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                username,
            })
        });
        Ok(PullRequest {
            number,
            title: require(json, "title")?,
            body: str_field(json, "description"),
            state,
            draft: json.get("draft").and_then(Value::as_bool).unwrap_or(false),
            author,
            source_branch: pointer("/source/branch/name")
                .ok_or_else(|| AppError::Network("unexpected answer: missing source".into()))?,
            target_branch: pointer("/destination/branch/name")
                .ok_or_else(|| AppError::Network("unexpected answer: missing target".into()))?,
            same_repo: source_repo.is_some() && source_repo == target_repo,
            source_clone_url: source_repo
                .as_ref()
                .map(|full| format!("https://bitbucket.org/{full}.git")),
            source_repo,
            created_at: str_field(json, "created_on"),
            updated_at: str_field(json, "updated_on"),
            web_url: pointer("/links/html/href")
                .ok_or_else(|| AppError::Network("pull request without web URL".into()))?,
        })
    }

    fn repo_path(&self, repo: &HostingInfo) -> String {
        format!("/repositories/{}", repo.path)
    }

    fn parse_default_branch(&self, json: &Value) -> Option<String> {
        json.pointer("/mainbranch/name")
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    fn error_message(&self, json: &Value) -> Option<String> {
        json.pointer("/error/message")
            .and_then(Value::as_str)
            .map(str::to_string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_user() {
        let u = Bitbucket
            .parse_user(&json!({
                "nickname":"bob","display_name":"Bob B",
                "links":{"avatar":{"href":"https://bb/a.png"}}
            }))
            .unwrap();
        assert_eq!(u.username, "bob");
        assert_eq!(u.display_name, "Bob B");
        assert_eq!(u.avatar_url.as_deref(), Some("https://bb/a.png"));
        assert!(Bitbucket.parse_user(&json!({"display_name":"x"})).is_err());
    }

    #[test]
    fn parses_repositories() {
        let page = json!({"next":"https://api.bitbucket.org/2.0/repositories?page=2","values":[{
            "name":"proj","full_name":"ws/proj","description":"d","is_private":true,
            "mainbranch":{"name":"main"},"updated_on":"2024-02-03T00:00:00+00:00",
            "links":{
                "html":{"href":"https://bitbucket.org/ws/proj"},
                "clone":[
                    {"name":"https","href":"https://bob@bitbucket.org/ws/proj.git"},
                    {"name":"ssh","href":"git@bitbucket.org:ws/proj.git"}
                ]}
        }]});
        let repos = Bitbucket.parse_repos(&page).unwrap();
        let r = &repos[0];
        assert_eq!(r.owner, "ws");
        assert_eq!(r.clone_https, "https://bitbucket.org/ws/proj.git");
        assert_eq!(
            r.clone_ssh.as_deref(),
            Some("git@bitbucket.org:ws/proj.git")
        );
        assert_eq!(r.default_branch.as_deref(), Some("main"));
        assert!(r.private);
        assert!(Bitbucket.has_more(&page, 1, 30));
        assert!(!Bitbucket.has_more(&json!({"values":[]}), 0, 30));
    }

    #[test]
    fn oauth_accounts_use_a_bearer_header_and_the_oauth_git_user() {
        let secret = Secret::OAuth {
            access_token: "acc".into(),
            refresh_token: None,
            expires_at: None,
            scopes: vec![],
        };
        assert_eq!(
            Bitbucket.auth_headers(&secret),
            vec![("Authorization".to_string(), "Bearer acc".to_string())]
        );
        let mut account = Account {
            id: "bitbucket:bitbucket.org:me".into(),
            provider: ProviderKind::Bitbucket,
            host: "bitbucket.org".into(),
            username: "me".into(),
            display_name: "Me".into(),
            avatar_url: None,
            created_at: 1,
            use_for_git: true,
            is_default: true,
            auth_kind: AuthKind::Oauth,
            needs_reauth: false,
            commit_identity: None,
        };
        assert_eq!(Bitbucket.git_username(&account), "x-token-auth");
        account.auth_kind = AuthKind::Token;
        assert_eq!(Bitbucket.git_username(&account), GIT_USERNAME);
    }

    #[test]
    fn basic_auth_header_uses_email_and_token() {
        let secret = Secret::Token {
            token: "tok".into(),
            auth_user: Some("me@x.io".into()),
        };
        let headers = Bitbucket.auth_headers(&secret);
        // base64("me@x.io:tok")
        assert_eq!(headers[0].1, "Basic bWVAeC5pbzp0b2s=");
    }

    #[test]
    fn query_quotes_are_neutralized() {
        let u = UserInfo {
            username: "u".into(),
            display_name: "u".into(),
            avatar_url: None,
        };
        let listing = Listing {
            scope: &RepoScope::All,
            query: "a\"b",
            sort: RepoSort::Updated,
        };
        let req = Bitbucket.repos_request(&u, &listing, 1, 30);
        assert!(req.query.contains(&("q".into(), "name ~ \"ab\"".into())));
        assert_eq!(req.path, "/repositories/u");
    }

    fn user() -> UserInfo {
        UserInfo {
            username: "u".into(),
            display_name: "u".into(),
            avatar_url: None,
        }
    }

    #[test]
    fn scopes_map_to_endpoints() {
        let scope = RepoScope::Namespace { slug: "ws".into() };
        let listing = Listing {
            scope: &scope,
            query: "",
            sort: RepoSort::Name,
        };
        let req = Bitbucket.repos_request(&user(), &listing, 1, 30);
        assert_eq!(req.path, "/repositories/ws");
        assert!(req.query.contains(&("sort".into(), "name".into())));
        let listing = Listing {
            scope: &RepoScope::Mine,
            query: "",
            sort: RepoSort::Updated,
        };
        let req = Bitbucket.repos_request(&user(), &listing, 1, 30);
        assert_eq!(req.path, "/repositories/u");

        // Cross-workspace scopes fan out over the workspaces with a role filter.
        assert_eq!(Bitbucket.workspace_role(&RepoScope::All), Some("member"));
        assert_eq!(Bitbucket.workspace_role(&RepoScope::Mine), Some("owner"));
        assert_eq!(Bitbucket.workspace_role(&scope), None);
        assert!(!Bitbucket.supports_starred());
    }

    #[test]
    fn never_uses_removed_cross_workspace_endpoints() {
        let scopes = [
            RepoScope::All,
            RepoScope::Mine,
            RepoScope::Starred,
            RepoScope::Namespace { slug: "ws".into() },
        ];
        for scope in &scopes {
            let listing = Listing {
                scope,
                query: "x",
                sort: RepoSort::Updated,
            };
            let path = Bitbucket.repos_request(&user(), &listing, 1, 30).path;
            assert_ne!(path, "/repositories");
            assert!(path.starts_with("/repositories/"), "{path}");
        }
        let ns = Bitbucket.namespaces_request(1, 100).path;
        assert_eq!(ns, "/user/workspaces");
        assert_ne!(ns, "/user/permissions/workspaces");
        assert_ne!(ns, "/workspaces");
    }

    #[test]
    fn parses_workspaces() {
        let page = json!({"values":[
            {"type":"workspace_access","workspace":{
                "slug":"acme","name":"Acme Inc","links":{"avatar":{"href":"https://bb/w.png"}}}},
            {"slug":"solo","name":"Solo","permission":"member","administrator":false},
            {"name":"no slug"}
        ]});
        let ws = Bitbucket.parse_namespaces(&page).unwrap();
        assert_eq!(ws[0].slug, "acme");
        assert_eq!(ws[0].name, "Acme Inc");
        assert_eq!(ws[0].avatar_url.as_deref(), Some("https://bb/w.png"));
        assert_eq!(ws[1].slug, "solo");
        assert_eq!(ws[1].kind, NamespaceKind::Workspace);
    }

    #[test]
    fn parses_fork_and_language() {
        let page = json!({"values":[{
            "name":"p","full_name":"ws/p","language":"rust","parent":{"full_name":"o/p"},
            "links":{"html":{"href":"https://bitbucket.org/ws/p"},
            "clone":[{"name":"https","href":"https://bitbucket.org/ws/p.git"}]}
        }]});
        let r = &Bitbucket.parse_repos(&page).unwrap()[0];
        assert!(r.fork);
        assert_eq!(r.language.as_deref(), Some("rust"));
        assert_eq!(r.stars, None);
    }

    #[test]
    fn create_needs_a_workspace_and_slugifies_the_name() {
        assert_eq!(repo_slug(" My Repo!! "), "my-repo");
        assert_eq!(repo_slug("a_b.c"), "a_b.c");
        let mut new = NewRepo {
            name: "My Repo".into(),
            description: None,
            private: true,
            init_readme: false,
            namespace: None,
            project_key: Some(" PROJ ".into()),
        };
        assert!(Bitbucket.create_request(&user(), &new).is_err());
        new.namespace = Some(crate::integrations::NamespaceRef {
            id: "acme".into(),
            slug: "acme".into(),
        });
        let (path, body) = Bitbucket.create_request(&user(), &new).unwrap();
        assert_eq!(path, "/repositories/acme/my-repo");
        assert_eq!(body["scm"], "git");
        assert_eq!(body["is_private"], true);
        assert_eq!(body["project"]["key"], "PROJ");
    }
}
