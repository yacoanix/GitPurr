//! Bitbucket Cloud (REST 2.0, HTTP Basic with the Atlassian e-mail and an API token).

use base64::Engine as _;
use serde_json::{Value, json};

use super::hosting::HostingInfo;
use super::pullrequest::{self, NewPullRequest, PrFilter, PrState, PrUser, PullRequest};
use super::{
    Account, ApiRequest, Provider, ProviderKind, RepoSummary, Secret, UserInfo, require, str_field,
    strip_userinfo,
};
use crate::error::{AppError, AppResult};

/// Fixed user name Bitbucket expects with an API token on HTTPS git remotes.
pub const GIT_USERNAME: &str = "x-bitbucket-api-token-auth";

pub struct Bitbucket;

impl Provider for Bitbucket {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Bitbucket
    }

    fn api_base(&self, _host: &str) -> String {
        "https://api.bitbucket.org/2.0".to_string()
    }

    fn auth_headers(&self, secret: &Secret) -> Vec<(String, String)> {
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

    fn repos_request(&self, _user: &UserInfo, query: &str, page: u32, per_page: u32) -> ApiRequest {
        let mut q = vec![
            ("role".to_string(), "member".to_string()),
            ("sort".into(), "-updated_on".into()),
            ("pagelen".into(), per_page.to_string()),
            ("page".into(), page.to_string()),
        ];
        if !query.is_empty() {
            let safe = query.replace(['"', '\\'], "");
            q.push(("q".into(), format!("name ~ \"{safe}\"")));
        }
        ApiRequest {
            path: "/repositories".into(),
            query: q,
        }
    }

    fn parse_repos(&self, json: &Value) -> AppResult<Vec<RepoSummary>> {
        let items = json
            .get("values")
            .and_then(Value::as_array)
            .ok_or_else(|| AppError::Network("unexpected answer: repositories".into()))?;
        items
            .iter()
            .map(|r| {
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
                })
            })
            .collect()
    }

    fn has_more(&self, json: &Value, _returned: usize, _per_page: u32) -> bool {
        json.get("next").and_then(Value::as_str).is_some()
    }

    fn git_username(&self, _account: &Account) -> String {
        GIT_USERNAME.to_string()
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
        let req = Bitbucket.repos_request(&u, "a\"b", 1, 30);
        assert!(req.query.contains(&("q".into(), "name ~ \"ab\"".into())));
    }
}
