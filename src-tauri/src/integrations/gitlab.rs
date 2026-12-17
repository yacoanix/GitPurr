//! GitLab.com and self-managed GitLab (REST v4, personal access token).

use serde_json::{Value, json};

use super::hosting::HostingInfo;
use super::oauth;
use super::oauth_config;
use super::pullrequest::{self, NewPullRequest, PrFilter, PrState, PrUser, PullRequest};
use super::{
    Account, ApiRequest, AuthKind, Listing, Namespace, NamespaceKind, NewRepo, Provider,
    ProviderKind, RepoScope, RepoSort, RepoSummary, Secret, UserInfo, bool_field, require,
    str_field, string_list,
};
use crate::error::{AppError, AppResult};
use crate::recent::now_secs;

pub struct GitLab;

impl Provider for GitLab {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Gitlab
    }

    fn api_base(&self, host: &str) -> String {
        format!("https://{host}/api/v4")
    }

    fn auth_headers(&self, secret: &Secret) -> Vec<(String, String)> {
        match secret {
            Secret::Token { token, .. } => vec![("PRIVATE-TOKEN".into(), token.clone())],
            // OAuth access tokens are not accepted in PRIVATE-TOKEN.
            Secret::OAuth { access_token, .. } => {
                vec![("Authorization".into(), format!("Bearer {access_token}"))]
            }
        }
    }

    fn user_path(&self) -> &'static str {
        "/user"
    }

    fn parse_user(&self, json: &Value) -> AppResult<UserInfo> {
        let username = require(json, "username")?;
        Ok(UserInfo {
            display_name: str_field(json, "name").unwrap_or_else(|| username.clone()),
            avatar_url: str_field(json, "avatar_url"),
            username,
        })
    }

    fn server_search(&self) -> bool {
        true
    }

    fn repos_request(
        &self,
        _user: &UserInfo,
        listing: &Listing,
        page: u32,
        per_page: u32,
    ) -> ApiRequest {
        let (order_by, sort) = match listing.sort {
            RepoSort::Updated => ("last_activity_at", "desc"),
            RepoSort::Name => ("name", "asc"),
        };
        let mut q = vec![
            ("order_by".to_string(), order_by.to_string()),
            ("sort".into(), sort.into()),
            ("per_page".into(), per_page.to_string()),
            ("page".into(), page.to_string()),
        ];
        let path = match listing.scope {
            RepoScope::All => {
                q.push(("membership".into(), "true".into()));
                "/projects".to_string()
            }
            RepoScope::Mine => {
                q.push(("owned".into(), "true".into()));
                "/projects".to_string()
            }
            RepoScope::Starred => {
                q.push(("starred".into(), "true".into()));
                "/projects".to_string()
            }
            RepoScope::Namespace { slug } => {
                q.push(("include_subgroups".into(), "true".into()));
                format!("/groups/{}/projects", pullrequest::encode_segment(slug))
            }
        };
        if !listing.query.is_empty() {
            q.push(("search".into(), listing.query.to_string()));
        }
        ApiRequest { path, query: q }
    }

    fn parse_repo(&self, r: &Value) -> AppResult<RepoSummary> {
        let full_name = require(r, "path_with_namespace")?;
        let owner = r
            .get("namespace")
            .and_then(|n| str_field(n, "full_path"))
            .unwrap_or_else(|| {
                full_name
                    .rsplit_once('/')
                    .map_or(String::new(), |(o, _)| o.to_string())
            });
        Ok(RepoSummary {
            name: require(r, "name")?,
            full_name,
            owner,
            description: str_field(r, "description"),
            // Only an explicit non-public visibility is private.
            private: r
                .get("visibility")
                .and_then(Value::as_str)
                .is_some_and(|v| v != "public"),
            clone_https: require(r, "http_url_to_repo")?,
            clone_ssh: str_field(r, "ssh_url_to_repo"),
            default_branch: str_field(r, "default_branch"),
            updated_at: str_field(r, "last_activity_at"),
            web_url: require(r, "web_url")?,
            fork: r.get("forked_from_project").is_some_and(|f| !f.is_null()),
            archived: bool_field(r, "archived"),
            language: None,
            stars: r.get("star_count").and_then(Value::as_u64),
            topics: {
                let topics = string_list(r, "topics");
                if topics.is_empty() {
                    string_list(r, "tag_list")
                } else {
                    topics
                }
            },
        })
    }

    fn namespaces_request(&self, page: u32, per_page: u32) -> ApiRequest {
        ApiRequest {
            path: "/groups".into(),
            query: vec![
                ("min_access_level".into(), "10".into()),
                ("top_level_only".into(), "true".into()),
                ("order_by".into(), "name".into()),
                ("sort".into(), "asc".into()),
                ("per_page".into(), per_page.to_string()),
                ("page".into(), page.to_string()),
            ],
        }
    }

    fn parse_namespaces(&self, json: &Value) -> AppResult<Vec<Namespace>> {
        let items = json
            .as_array()
            .ok_or_else(|| AppError::Network("unexpected answer: groups".into()))?;
        items
            .iter()
            .map(|g| {
                let slug = require(g, "full_path")?;
                let id = g
                    .get("id")
                    .and_then(Value::as_u64)
                    .map(|n| n.to_string())
                    .ok_or_else(|| AppError::Network("unexpected answer: group id".into()))?;
                Ok(Namespace {
                    id,
                    name: str_field(g, "name").unwrap_or_else(|| slug.clone()),
                    slug,
                    avatar_url: str_field(g, "avatar_url"),
                    kind: NamespaceKind::Group,
                })
            })
            .collect()
    }

    fn create_request(&self, _user: &UserInfo, new: &NewRepo) -> AppResult<(String, Value)> {
        let mut body = json!({
            "name": new.name.trim(),
            "description": new.description.as_deref().unwrap_or("").trim(),
            "visibility": if new.private { "private" } else { "public" },
            "initialize_with_readme": new.init_readme,
        });
        if let Some(ns) = &new.namespace {
            let id: u64 = ns
                .id
                .parse()
                .map_err(|_| AppError::Other("the group id is not valid".into()))?;
            body["namespace_id"] = json!(id);
        }
        Ok(("/projects".to_string(), body))
    }

    fn create_scope(&self) -> &'static str {
        "the 'api' scope"
    }

    fn git_username(&self, account: &Account) -> String {
        // OAuth tokens authenticate git over HTTPS as the fixed user `oauth2`.
        match account.auth_kind {
            AuthKind::Oauth => "oauth2".to_string(),
            AuthKind::Token => account.username.clone(),
        }
    }

    fn refresh_oauth(&self, account: &Account, secret: &Secret) -> AppResult<Option<Secret>> {
        let Some(cfg) = oauth_config::config_for(ProviderKind::Gitlab, &account.host) else {
            return Ok(None);
        };
        oauth::refresh_secret(&oauth::ReqwestPost, &cfg, secret, now_secs()).map(Some)
    }

    fn token_url(&self, host: &str) -> String {
        format!(
            "https://{host}/-/user_settings/personal_access_tokens?name=GitPurr&scopes=api,read_user,read_repository,write_repository"
        )
    }

    fn pr_list_request(
        &self,
        repo: &HostingInfo,
        filter: PrFilter,
        page: u32,
        per_page: u32,
    ) -> ApiRequest {
        let state = match filter {
            PrFilter::Open => "opened",
            PrFilter::Closed => "closed",
            PrFilter::Merged => "merged",
            PrFilter::All => "all",
        };
        pullrequest::request(
            format!("{}/merge_requests", self.repo_path(repo)),
            vec![
                ("state", state.to_string()),
                ("scope", "all".into()),
                ("order_by", "updated_at".into()),
                ("sort", "desc".into()),
                ("per_page", per_page.to_string()),
                ("page", page.to_string()),
            ],
        )
    }

    fn pr_detail_path(&self, repo: &HostingInfo, number: u64) -> String {
        format!("{}/merge_requests/{number}", self.repo_path(repo))
    }

    fn pr_create_request(&self, repo: &HostingInfo, new: &NewPullRequest) -> (String, Value) {
        let title = new.title.trim();
        let title = if new.draft {
            format!("Draft: {title}")
        } else {
            title.to_string()
        };
        (
            format!("{}/merge_requests", self.repo_path(repo)),
            json!({
                "source_branch": new.source,
                "target_branch": new.target,
                "title": title,
                "description": new.body,
            }),
        )
    }

    fn parse_pr(&self, json: &Value) -> AppResult<PullRequest> {
        let number = json
            .get("iid")
            .and_then(Value::as_u64)
            .ok_or_else(|| AppError::Network("unexpected answer: missing field 'iid'".into()))?;
        let state = match str_field(json, "state").as_deref() {
            Some("merged") => PrState::Merged,
            Some("closed") => PrState::Closed,
            _ => PrState::Open,
        };
        let flag = |key: &str| json.get(key).and_then(Value::as_bool).unwrap_or(false);
        let title = require(json, "title")?;
        let prefixed = strip_draft_prefix(&title);
        let draft = flag("draft") || flag("work_in_progress") || prefixed.is_some();
        let author = json.get("author").and_then(|u| {
            let username = str_field(u, "username")?;
            Some(PrUser {
                display_name: str_field(u, "name").unwrap_or_else(|| username.clone()),
                avatar_url: str_field(u, "avatar_url"),
                username,
            })
        });
        let same_repo = match (
            json.get("source_project_id").and_then(Value::as_u64),
            json.get("target_project_id").and_then(Value::as_u64),
        ) {
            (Some(s), Some(t)) => s == t,
            _ => true,
        };
        Ok(PullRequest {
            number,
            title: prefixed.map_or(title.clone(), str::to_string),
            body: str_field(json, "description"),
            state,
            draft,
            author,
            source_branch: require(json, "source_branch")?,
            target_branch: require(json, "target_branch")?,
            source_repo: None,
            same_repo,
            source_clone_url: None,
            created_at: str_field(json, "created_at"),
            updated_at: str_field(json, "updated_at"),
            web_url: require(json, "web_url")?,
        })
    }

    fn repo_path(&self, repo: &HostingInfo) -> String {
        format!("/projects/{}", pullrequest::encode_segment(&repo.path))
    }

    fn parse_default_branch(&self, json: &Value) -> Option<String> {
        str_field(json, "default_branch")
    }

    /// `message` is a string, a list of strings or a map of field to messages.
    fn error_message(&self, json: &Value) -> Option<String> {
        fn flatten(v: &Value, out: &mut Vec<String>) {
            match v {
                Value::String(s) if !s.is_empty() => out.push(s.clone()),
                Value::Array(items) => items.iter().for_each(|i| flatten(i, out)),
                Value::Object(map) => map.values().for_each(|i| flatten(i, out)),
                _ => {}
            }
        }
        let mut parts = Vec::new();
        flatten(
            json.get("message").or_else(|| json.get("error"))?,
            &mut parts,
        );
        (!parts.is_empty()).then(|| parts.join("; "))
    }
}

/// Title without its `Draft:` / `[Draft]` marker, `None` when it has none.
fn strip_draft_prefix(title: &str) -> Option<&str> {
    let t = title.trim_start();
    let lower = t.to_ascii_lowercase();
    for marker in ["draft:", "[draft]", "(draft)"] {
        if lower.starts_with(marker) {
            return Some(t[marker.len()..].trim_start());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn account(kind: AuthKind) -> Account {
        Account {
            id: "gitlab:gitlab.com:bob".into(),
            provider: ProviderKind::Gitlab,
            host: "gitlab.com".into(),
            username: "bob".into(),
            display_name: "Bob".into(),
            avatar_url: None,
            created_at: 0,
            use_for_git: true,
            is_default: true,
            auth_kind: kind,
            needs_reauth: false,
            commit_identity: None,
        }
    }

    #[test]
    fn git_username_is_oauth2_only_for_oauth_accounts() {
        assert_eq!(GitLab.git_username(&account(AuthKind::Oauth)), "oauth2");
        assert_eq!(GitLab.git_username(&account(AuthKind::Token)), "bob");
    }

    #[test]
    fn oauth_tokens_use_the_bearer_header() {
        let pat = Secret::Token {
            token: "glpat".into(),
            auth_user: None,
        };
        assert_eq!(GitLab.auth_headers(&pat)[0].0, "PRIVATE-TOKEN");
        let oauth = Secret::OAuth {
            access_token: "at".into(),
            refresh_token: None,
            expires_at: None,
            scopes: vec![],
        };
        assert_eq!(
            GitLab.auth_headers(&oauth),
            vec![("Authorization".to_string(), "Bearer at".to_string())]
        );
    }

    #[test]
    fn parses_user() {
        let u = GitLab
            .parse_user(
                &json!({"username":"tanuki","name":"Tanuki","avatar_url":"https://g/a.png"}),
            )
            .unwrap();
        assert_eq!(u.username, "tanuki");
        assert_eq!(u.display_name, "Tanuki");
        assert!(GitLab.parse_user(&json!({"name":"x"})).is_err());
    }

    #[test]
    fn parses_projects() {
        let repos = GitLab
            .parse_repos(&json!([{
                "name":"app","path_with_namespace":"grp/sub/app",
                "namespace":{"full_path":"grp/sub"},"description":null,
                "visibility":"private","http_url_to_repo":"https://gitlab.com/grp/sub/app.git",
                "ssh_url_to_repo":"git@gitlab.com:grp/sub/app.git","default_branch":"main",
                "last_activity_at":"2024-05-05T10:00:00Z","web_url":"https://gitlab.com/grp/sub/app"
            }]))
            .unwrap();
        let r = &repos[0];
        assert_eq!(r.owner, "grp/sub");
        assert!(r.private);
        assert_eq!(r.description, None);
        assert_eq!(r.clone_https, "https://gitlab.com/grp/sub/app.git");
    }

    #[test]
    fn search_is_sent_to_the_server() {
        let u = UserInfo {
            username: "u".into(),
            display_name: "u".into(),
            avatar_url: None,
        };
        let listing = Listing {
            scope: &RepoScope::All,
            query: "foo",
            sort: RepoSort::Updated,
        };
        let req = GitLab.repos_request(&u, &listing, 2, 30);
        assert_eq!(req.path, "/projects");
        assert!(req.query.contains(&("search".into(), "foo".into())));
        assert!(req.query.contains(&("page".into(), "2".into())));
        assert!(req.query.contains(&("membership".into(), "true".into())));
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
        GitLab.repos_request(&user(), &listing, 1, 30)
    }

    #[test]
    fn scopes_map_to_endpoints() {
        let mine = request(RepoScope::Mine, RepoSort::Name);
        assert!(mine.query.contains(&("owned".into(), "true".into())));
        assert!(mine.query.contains(&("order_by".into(), "name".into())));
        assert!(mine.query.contains(&("sort".into(), "asc".into())));
        let starred = request(RepoScope::Starred, RepoSort::Updated);
        assert!(starred.query.contains(&("starred".into(), "true".into())));
        let group = request(
            RepoScope::Namespace {
                slug: "grp/sub".into(),
            },
            RepoSort::Updated,
        );
        assert_eq!(group.path, "/groups/grp%2Fsub/projects");
        assert!(
            group
                .query
                .contains(&("include_subgroups".into(), "true".into()))
        );
    }

    #[test]
    fn parses_flags_and_extras() {
        let r = GitLab
            .parse_repo(&json!({
                "name":"app","path_with_namespace":"grp/app","visibility":"public",
                "http_url_to_repo":"https://gitlab.com/grp/app.git","web_url":"https://gitlab.com/grp/app",
                "forked_from_project":{"id":1},"archived":true,"star_count":7,
                "topics":["rust","git"]
            }))
            .unwrap();
        assert!(r.fork && r.archived && !r.private);
        assert_eq!(r.stars, Some(7));
        assert_eq!(r.topics, vec!["rust", "git"]);
        assert_eq!(r.language, None);
    }

    #[test]
    fn parses_groups() {
        let groups = GitLab
            .parse_namespaces(&json!([
                {"id": 12, "name": "Acme", "full_path": "acme", "avatar_url": null}
            ]))
            .unwrap();
        assert_eq!(groups[0].id, "12");
        assert_eq!(groups[0].slug, "acme");
        assert_eq!(groups[0].kind, NamespaceKind::Group);
        assert!(GitLab.parse_namespaces(&json!({"message":"x"})).is_err());
    }

    #[test]
    fn create_body_uses_the_group_id() {
        let new = NewRepo {
            name: " app ".into(),
            description: Some("d".into()),
            private: true,
            init_readme: true,
            namespace: Some(crate::integrations::NamespaceRef {
                id: "12".into(),
                slug: "acme".into(),
            }),
            project_key: None,
        };
        let (path, body) = GitLab.create_request(&user(), &new).unwrap();
        assert_eq!(path, "/projects");
        assert_eq!(body["name"], "app");
        assert_eq!(body["namespace_id"], 12);
        assert_eq!(body["visibility"], "private");
        assert_eq!(body["initialize_with_readme"], true);
        let personal = NewRepo {
            namespace: None,
            ..new.clone()
        };
        let (_, body) = GitLab.create_request(&user(), &personal).unwrap();
        assert!(body.get("namespace_id").is_none());
        let bad = NewRepo {
            namespace: Some(crate::integrations::NamespaceRef {
                id: "x".into(),
                slug: "x".into(),
            }),
            ..new
        };
        assert!(GitLab.create_request(&user(), &bad).is_err());
    }
}
