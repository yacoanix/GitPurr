//! GitLab.com and self-managed GitLab (REST v4, personal access token).

use serde_json::Value;

use super::{
    Account, ApiRequest, Provider, ProviderKind, RepoSummary, Secret, UserInfo, require, str_field,
};
use crate::error::{AppError, AppResult};

pub struct GitLab;

impl Provider for GitLab {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Gitlab
    }

    fn api_base(&self, host: &str) -> String {
        format!("https://{host}/api/v4")
    }

    fn auth_headers(&self, secret: &Secret) -> Vec<(String, String)> {
        vec![("PRIVATE-TOKEN".into(), secret.token().to_string())]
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

    fn repos_request(&self, _user: &UserInfo, query: &str, page: u32, per_page: u32) -> ApiRequest {
        let mut q = vec![
            ("membership".to_string(), "true".to_string()),
            ("simple".into(), "true".into()),
            ("order_by".into(), "last_activity_at".into()),
            ("per_page".into(), per_page.to_string()),
            ("page".into(), page.to_string()),
        ];
        if !query.is_empty() {
            q.push(("search".into(), query.to_string()));
        }
        ApiRequest {
            path: "/projects".into(),
            query: q,
        }
    }

    fn parse_repos(&self, json: &Value) -> AppResult<Vec<RepoSummary>> {
        let items = json
            .as_array()
            .ok_or_else(|| AppError::Network("unexpected answer: projects".into()))?;
        items
            .iter()
            .map(|r| {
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
                    // `simple` listings may omit visibility; only an explicit non-public is private.
                    private: r
                        .get("visibility")
                        .and_then(Value::as_str)
                        .is_some_and(|v| v != "public"),
                    clone_https: require(r, "http_url_to_repo")?,
                    clone_ssh: str_field(r, "ssh_url_to_repo"),
                    default_branch: str_field(r, "default_branch"),
                    updated_at: str_field(r, "last_activity_at"),
                    web_url: require(r, "web_url")?,
                })
            })
            .collect()
    }

    fn git_username(&self, account: &Account) -> String {
        account.username.clone()
    }

    fn token_url(&self, host: &str) -> String {
        format!(
            "https://{host}/-/user_settings/personal_access_tokens?name=GitPurr&scopes=api,read_user,read_repository,write_repository"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
        let req = GitLab.repos_request(&u, "foo", 2, 30);
        assert!(req.query.contains(&("search".into(), "foo".into())));
        assert!(req.query.contains(&("page".into(), "2".into())));
    }
}
