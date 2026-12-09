//! GitLab.com and self-managed GitLab (REST v4, personal access token).

use serde_json::{Value, json};

use super::hosting::HostingInfo;
use super::pullrequest::{self, NewPullRequest, PrFilter, PrState, PrUser, PullRequest};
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
