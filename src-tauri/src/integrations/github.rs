//! GitHub and GitHub Enterprise (REST v3, token as Bearer).

use reqwest::header::HeaderMap;
use serde_json::Value;

use serde_json::json;

use super::hosting::HostingInfo;
use super::pullrequest::{self, NewPullRequest, PrFilter, PrUser, PullRequest};
use super::{
    Account, ApiRequest, Listing, Namespace, NamespaceKind, NewRepo, Provider, ProviderKind,
    RepoScope, RepoSort, RepoSummary, Secret, UserInfo, bool_field, require, str_field,
    string_list,
};
use crate::error::{AppError, AppResult};

pub struct GitHub;

impl Provider for GitHub {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Github
    }

    fn api_base(&self, host: &str) -> String {
        if host == "github.com" {
            "https://api.github.com".to_string()
        } else {
            format!("https://{host}/api/v3")
        }
    }

    fn auth_headers(&self, secret: &Secret) -> Vec<(String, String)> {
        vec![
            ("Authorization".into(), format!("Bearer {}", secret.token())),
            ("X-GitHub-Api-Version".into(), "2022-11-28".into()),
        ]
    }

    fn user_path(&self) -> &'static str {
        "/user"
    }

    fn parse_user(&self, json: &Value) -> AppResult<UserInfo> {
        let username = require(json, "login")?;
        Ok(UserInfo {
            display_name: str_field(json, "name").unwrap_or_else(|| username.clone()),
            avatar_url: str_field(json, "avatar_url"),
            username,
        })
    }

    fn server_search(&self) -> bool {
        false
    }

    fn repos_request(
        &self,
        _user: &UserInfo,
        listing: &Listing,
        page: u32,
        per_page: u32,
    ) -> ApiRequest {
        let by_name = listing.sort == RepoSort::Name;
        let (sort, direction) = if by_name {
            ("full_name", "asc")
        } else {
            ("updated", "desc")
        };
        let mut query = vec![
            ("per_page".to_string(), per_page.to_string()),
            ("page".to_string(), page.to_string()),
        ];
        let path = match listing.scope {
            RepoScope::All => {
                query.push((
                    "affiliation".into(),
                    "owner,collaborator,organization_member".into(),
                ));
                "/user/repos".to_string()
            }
            RepoScope::Mine => {
                query.push(("affiliation".into(), "owner".into()));
                "/user/repos".to_string()
            }
            RepoScope::Namespace { slug } => {
                format!("/orgs/{}/repos", pullrequest::encode_segment(slug))
            }
            // Starred listings only sort by star date or update: the UI sorts names itself.
            RepoScope::Starred => {
                query.push(("sort".into(), "updated".into()));
                query.push(("direction".into(), "desc".into()));
                return ApiRequest {
                    path: "/user/starred".into(),
                    query,
                };
            }
        };
        query.push(("sort".into(), sort.into()));
        query.push(("direction".into(), direction.into()));
        ApiRequest { path, query }
    }

    fn parse_repo(&self, r: &Value) -> AppResult<RepoSummary> {
        let full_name = require(r, "full_name")?;
        Ok(RepoSummary {
            name: require(r, "name")?,
            owner: r
                .get("owner")
                .and_then(|o| str_field(o, "login"))
                .unwrap_or_else(|| full_name.split('/').next().unwrap_or("").to_string()),
            full_name,
            description: str_field(r, "description"),
            private: bool_field(r, "private"),
            clone_https: require(r, "clone_url")?,
            clone_ssh: str_field(r, "ssh_url"),
            default_branch: str_field(r, "default_branch"),
            updated_at: str_field(r, "pushed_at").or_else(|| str_field(r, "updated_at")),
            web_url: require(r, "html_url")?,
            fork: bool_field(r, "fork"),
            archived: bool_field(r, "archived"),
            language: str_field(r, "language"),
            stars: r.get("stargazers_count").and_then(Value::as_u64),
            topics: string_list(r, "topics"),
        })
    }

    fn namespaces_request(&self, page: u32, per_page: u32) -> ApiRequest {
        ApiRequest {
            path: "/user/orgs".into(),
            query: vec![
                ("per_page".into(), per_page.to_string()),
                ("page".into(), page.to_string()),
            ],
        }
    }

    fn parse_namespaces(&self, json: &Value) -> AppResult<Vec<Namespace>> {
        let items = json
            .as_array()
            .ok_or_else(|| AppError::Network("unexpected answer: organizations".into()))?;
        items
            .iter()
            .map(|o| {
                let login = require(o, "login")?;
                Ok(Namespace {
                    id: login.clone(),
                    name: login.clone(),
                    slug: login,
                    avatar_url: str_field(o, "avatar_url"),
                    kind: NamespaceKind::Organization,
                })
            })
            .collect()
    }

    fn create_request(&self, _user: &UserInfo, new: &NewRepo) -> AppResult<(String, Value)> {
        let path = match &new.namespace {
            Some(ns) => format!("/orgs/{}/repos", pullrequest::encode_segment(&ns.slug)),
            None => "/user/repos".to_string(),
        };
        Ok((
            path,
            json!({
                "name": new.name.trim(),
                "description": new.description.as_deref().unwrap_or("").trim(),
                "private": new.private,
                "auto_init": new.init_readme,
            }),
        ))
    }

    fn create_scope(&self) -> &'static str {
        "the 'repo' scope (or 'Administration: write' for a fine-grained token); organizations also need 'read:org'"
    }

    /// Classic tokens report their scopes; fine-grained ones do not (and are accepted).
    fn check_scopes(&self, headers: &HeaderMap) -> AppResult<()> {
        let Some(scopes) = headers.get("x-oauth-scopes").and_then(|v| v.to_str().ok()) else {
            return Ok(());
        };
        let has = |s: &str| scopes.split(',').any(|x| x.trim() == s);
        if has("repo") || has("public_repo") {
            Ok(())
        } else {
            Err(AppError::InsufficientScopes(
                "the token needs the 'repo' scope".into(),
            ))
        }
    }

    fn git_username(&self, account: &Account) -> String {
        account.username.clone()
    }

    fn token_url(&self, host: &str) -> String {
        format!(
            "https://{host}/settings/tokens/new?scopes=repo,read:user,read:org,user:email&description=GitPurr"
        )
    }

    fn pr_list_request(
        &self,
        repo: &HostingInfo,
        filter: PrFilter,
        page: u32,
        per_page: u32,
    ) -> ApiRequest {
        // GitHub has no "merged" state: merged ones are closed and filtered after parsing.
        let state = match filter {
            PrFilter::Open => "open",
            PrFilter::Closed | PrFilter::Merged => "closed",
            PrFilter::All => "all",
        };
        pullrequest::request(
            format!("/repos/{}/pulls", repo.path),
            vec![
                ("state", state.to_string()),
                ("sort", "updated".into()),
                ("direction", "desc".into()),
                ("per_page", per_page.to_string()),
                ("page", page.to_string()),
            ],
        )
    }

    fn pr_detail_path(&self, repo: &HostingInfo, number: u64) -> String {
        format!("/repos/{}/pulls/{number}", repo.path)
    }

    fn pr_create_request(&self, repo: &HostingInfo, new: &NewPullRequest) -> (String, Value) {
        (
            format!("/repos/{}/pulls", repo.path),
            json!({
                "title": new.title.trim(),
                "head": new.source,
                "base": new.target,
                "body": new.body,
                "draft": new.draft,
            }),
        )
    }

    fn parse_pr(&self, json: &Value) -> AppResult<PullRequest> {
        let number = json
            .get("number")
            .and_then(Value::as_u64)
            .ok_or_else(|| AppError::Network("unexpected answer: missing field 'number'".into()))?;
        let merged = json.get("merged_at").is_some_and(|v| !v.is_null());
        let closed = str_field(json, "state").as_deref() == Some("closed");
        let head_repo = json.pointer("/head/repo");
        let source_repo = head_repo.and_then(|r| str_field(r, "full_name"));
        let base_repo = json
            .pointer("/base/repo")
            .and_then(|r| str_field(r, "full_name"));
        let same_repo = source_repo.is_some() && source_repo == base_repo;
        let author = json.get("user").and_then(|u| {
            let username = str_field(u, "login")?;
            Some(PrUser {
                display_name: username.clone(),
                avatar_url: str_field(u, "avatar_url"),
                username,
            })
        });
        Ok(PullRequest {
            number,
            title: require(json, "title")?,
            body: str_field(json, "body"),
            state: pullrequest::pr_state_from_flags(merged, closed),
            draft: json.get("draft").and_then(Value::as_bool).unwrap_or(false),
            author,
            source_branch: json
                .pointer("/head/ref")
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| AppError::Network("unexpected answer: missing source".into()))?,
            target_branch: json
                .pointer("/base/ref")
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| AppError::Network("unexpected answer: missing target".into()))?,
            source_clone_url: head_repo.and_then(|r| str_field(r, "clone_url")),
            source_repo,
            same_repo,
            created_at: str_field(json, "created_at"),
            updated_at: str_field(json, "updated_at"),
            web_url: require(json, "html_url")?,
        })
    }

    fn repo_path(&self, repo: &HostingInfo) -> String {
        format!("/repos/{}", repo.path)
    }

    fn parse_default_branch(&self, json: &Value) -> Option<String> {
        str_field(json, "default_branch")
    }

    fn error_message(&self, json: &Value) -> Option<String> {
        let details: Vec<String> = json
            .get("errors")
            .and_then(Value::as_array)
            .map(|errs| {
                errs.iter()
                    .filter_map(|e| {
                        e.as_str()
                            .map(str::to_string)
                            .or_else(|| str_field(e, "message"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if details.is_empty() {
            str_field(json, "message")
        } else {
            Some(details.join("; "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_user() {
        let u = GitHub
            .parse_user(&json!({"login":"octo","name":"Octo Cat","avatar_url":"https://a/1"}))
            .unwrap();
        assert_eq!(u.username, "octo");
        assert_eq!(u.display_name, "Octo Cat");
        assert_eq!(u.avatar_url.as_deref(), Some("https://a/1"));
        let u = GitHub
            .parse_user(&json!({"login":"x","name":null}))
            .unwrap();
        assert_eq!(u.display_name, "x");
        assert!(GitHub.parse_user(&json!({})).is_err());
    }

    #[test]
    fn parses_repos() {
        let repos = GitHub
            .parse_repos(&json!([{
                "name":"hello","full_name":"octo/hello","owner":{"login":"octo"},
                "description":"hi","private":true,
                "clone_url":"https://github.com/octo/hello.git",
                "ssh_url":"git@github.com:octo/hello.git","default_branch":"main",
                "pushed_at":"2024-01-02T03:04:05Z","updated_at":"2024-01-01T00:00:00Z",
                "html_url":"https://github.com/octo/hello"
            }]))
            .unwrap();
        assert_eq!(repos.len(), 1);
        let r = &repos[0];
        assert_eq!(r.full_name, "octo/hello");
        assert_eq!(r.owner, "octo");
        assert!(r.private);
        assert_eq!(
            r.clone_ssh.as_deref(),
            Some("git@github.com:octo/hello.git")
        );
        assert_eq!(r.updated_at.as_deref(), Some("2024-01-02T03:04:05Z"));
        assert!(GitHub.parse_repos(&json!({"message":"x"})).is_err());
    }

    fn user() -> UserInfo {
        UserInfo {
            username: "u".into(),
            display_name: "u".into(),
            avatar_url: None,
        }
    }

    fn request(scope: RepoScope, sort: RepoSort) -> ApiRequest {
        let listing = Listing {
            scope: &scope,
            query: "",
            sort,
        };
        GitHub.repos_request(&user(), &listing, 3, 30)
    }

    #[test]
    fn scopes_map_to_endpoints() {
        let all = request(RepoScope::All, RepoSort::Updated);
        assert_eq!(all.path, "/user/repos");
        assert!(all.query.contains(&("page".into(), "3".into())));
        assert!(all.query.contains(&("sort".into(), "updated".into())));
        let mine = request(RepoScope::Mine, RepoSort::Name);
        assert!(mine.query.contains(&("affiliation".into(), "owner".into())));
        assert!(mine.query.contains(&("sort".into(), "full_name".into())));
        assert!(mine.query.contains(&("direction".into(), "asc".into())));
        let org = request(
            RepoScope::Namespace {
                slug: "acme".into(),
            },
            RepoSort::Updated,
        );
        assert_eq!(org.path, "/orgs/acme/repos");
        let starred = request(RepoScope::Starred, RepoSort::Name);
        assert_eq!(starred.path, "/user/starred");
        assert!(starred.query.contains(&("sort".into(), "updated".into())));
    }

    #[test]
    fn parses_flags_and_extras() {
        let r = GitHub
            .parse_repo(&json!({
                "name":"x","full_name":"o/x","clone_url":"https://github.com/o/x.git",
                "html_url":"https://github.com/o/x","fork":true,"archived":true,
                "language":"Rust","stargazers_count":42,"topics":["cli","git"],"private":false
            }))
            .unwrap();
        assert!(r.fork && r.archived && !r.private);
        assert_eq!(r.language.as_deref(), Some("Rust"));
        assert_eq!(r.stars, Some(42));
        assert_eq!(r.topics, vec!["cli", "git"]);
    }

    #[test]
    fn parses_organizations() {
        let orgs = GitHub
            .parse_namespaces(&json!([{"login":"acme","avatar_url":"https://a/o.png"}]))
            .unwrap();
        assert_eq!(orgs[0].slug, "acme");
        assert_eq!(orgs[0].kind, NamespaceKind::Organization);
        assert!(GitHub.parse_namespaces(&json!({})).is_err());
    }

    #[test]
    fn create_goes_to_the_user_or_the_org() {
        let mut new = NewRepo {
            name: " proj ".into(),
            description: Some("d".into()),
            private: true,
            init_readme: true,
            namespace: None,
            project_key: None,
        };
        let (path, body) = GitHub.create_request(&user(), &new).unwrap();
        assert_eq!(path, "/user/repos");
        assert_eq!(body["name"], "proj");
        assert_eq!(body["private"], true);
        assert_eq!(body["auto_init"], true);
        new.namespace = Some(crate::integrations::NamespaceRef {
            id: "acme".into(),
            slug: "acme".into(),
        });
        let (path, _) = GitHub.create_request(&user(), &new).unwrap();
        assert_eq!(path, "/orgs/acme/repos");
    }

    #[test]
    fn api_base_for_enterprise() {
        assert_eq!(GitHub.api_base("github.com"), "https://api.github.com");
        assert_eq!(GitHub.api_base("ghe.example"), "https://ghe.example/api/v3");
    }

    #[test]
    fn scopes_are_checked_when_reported() {
        let mut h = HeaderMap::new();
        assert!(GitHub.check_scopes(&h).is_ok());
        h.insert("x-oauth-scopes", "read:user".parse().unwrap());
        assert!(GitHub.check_scopes(&h).is_err());
        h.insert("x-oauth-scopes", "read:user, repo".parse().unwrap());
        assert!(GitHub.check_scopes(&h).is_ok());
    }
}
