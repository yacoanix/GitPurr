//! Fixture-based tests of the pull request parsing and request building of every provider.

use serde_json::{Value, json};

use super::bitbucket::Bitbucket;
use super::github::GitHub;
use super::gitlab::GitLab;
use super::hosting::HostingInfo;
use super::pullrequest::{NewPullRequest, PrFilter, PrState, PullRequest};
use super::{AppError, ErrorContext, Provider, ProviderKind, map_status};

fn repo(kind: ProviderKind, path: &str) -> HostingInfo {
    let (owner, name) = path.rsplit_once('/').unwrap();
    HostingInfo {
        provider: kind,
        host: kind.default_host().into(),
        path: path.into(),
        owner: owner.into(),
        name: name.into(),
        web_url: format!("https://{}/{path}", kind.default_host()),
        remote: "origin".into(),
        account_id: None,
        ambiguous: false,
    }
}

fn new_pr(draft: bool) -> NewPullRequest {
    NewPullRequest {
        source: "feat".into(),
        target: "main".into(),
        title: " T ".into(),
        body: "b".into(),
        draft,
    }
}

fn parse_all(p: &dyn Provider, json: &Value) -> Vec<PullRequest> {
    p.pr_items(json)
        .unwrap()
        .iter()
        .map(|i| p.parse_pr(i).unwrap())
        .collect()
}

// ------------------------------------------------------------------ github

fn github_fixture() -> Value {
    json!([
        {
            "number": 12, "title": "Add feature", "body": "Closes #3",
            "state": "open", "draft": true, "merged_at": null,
            "html_url": "https://github.com/octo/hello/pull/12",
            "created_at": "2024-01-01T00:00:00Z", "updated_at": "2024-01-02T00:00:00Z",
            "user": {"login": "hubot", "avatar_url": "https://a/hubot.png"},
            "head": {"ref": "feat/x", "repo": {
                "full_name": "fork/hello", "clone_url": "https://github.com/fork/hello.git"}},
            "base": {"ref": "main", "repo": {"full_name": "octo/hello"}}
        },
        {
            "number": 9, "title": "Fix", "body": null, "state": "closed",
            "merged_at": "2024-01-03T00:00:00Z",
            "html_url": "https://github.com/octo/hello/pull/9",
            "user": null,
            "head": {"ref": "fix", "repo": {"full_name": "octo/hello",
                "clone_url": "https://github.com/octo/hello.git"}},
            "base": {"ref": "main", "repo": {"full_name": "octo/hello"}}
        },
        {
            "number": 8, "title": "Gone fork", "state": "closed", "merged_at": null,
            "html_url": "https://github.com/octo/hello/pull/8",
            "head": {"ref": "x", "repo": null},
            "base": {"ref": "main", "repo": {"full_name": "octo/hello"}}
        }
    ])
}

#[test]
fn github_parses_a_listing() {
    let prs = parse_all(&GitHub, &github_fixture());
    let open = &prs[0];
    assert_eq!(open.number, 12);
    assert_eq!(open.state, PrState::Open);
    assert!(open.draft);
    assert!(!open.same_repo);
    assert_eq!(open.source_repo.as_deref(), Some("fork/hello"));
    assert_eq!(
        open.source_clone_url.as_deref(),
        Some("https://github.com/fork/hello.git")
    );
    let author = open.author.as_ref().unwrap();
    assert_eq!(author.username, "hubot");
    assert_eq!(author.avatar_url.as_deref(), Some("https://a/hubot.png"));
    assert_eq!(open.source_branch, "feat/x");
    assert_eq!(open.target_branch, "main");
    assert_eq!(open.body.as_deref(), Some("Closes #3"));
    assert_eq!(prs[1].state, PrState::Merged);
    assert!(prs[1].same_repo);
    assert!(prs[1].author.is_none());
    assert_eq!(prs[2].state, PrState::Closed);
    assert!(!prs[2].same_repo);
    assert_eq!(prs[2].source_repo, None);
}

#[test]
fn github_rejects_malformed_answers() {
    assert!(GitHub.pr_items(&json!({"message": "x"})).is_err());
    assert!(GitHub.parse_pr(&json!({"title": "x"})).is_err());
}

#[test]
fn github_builds_requests() {
    let r = repo(ProviderKind::Github, "octo/hello");
    let req = GitHub.pr_list_request(&r, PrFilter::Merged, 2, 50);
    assert_eq!(req.path, "/repos/octo/hello/pulls");
    assert!(req.query.contains(&("state".into(), "closed".into())));
    assert!(req.query.contains(&("page".into(), "2".into())));
    let req = GitHub.pr_list_request(&r, PrFilter::Open, 1, 50);
    assert!(req.query.contains(&("state".into(), "open".into())));
    let (path, body) = GitHub.pr_create_request(&r, &new_pr(true));
    assert_eq!(path, "/repos/octo/hello/pulls");
    assert_eq!(
        body,
        json!({"title":"T","head":"feat","base":"main","body":"b","draft":true})
    );
    assert_eq!(GitHub.pr_detail_path(&r, 5), "/repos/octo/hello/pulls/5");
    assert_eq!(GitHub.repo_path(&r), "/repos/octo/hello");
}

#[test]
fn github_explains_errors() {
    let e = json!({"message":"Validation Failed","errors":[
        {"resource":"PullRequest","code":"custom",
         "message":"A pull request already exists for octo:feat."}]});
    assert_eq!(
        GitHub.error_message(&e).as_deref(),
        Some("A pull request already exists for octo:feat.")
    );
    assert_eq!(
        GitHub
            .error_message(&json!({"message":"Not Found"}))
            .as_deref(),
        Some("Not Found")
    );
    assert_eq!(
        GitHub
            .parse_default_branch(&json!({"default_branch":"trunk"}))
            .as_deref(),
        Some("trunk")
    );
}

// ------------------------------------------------------------------ gitlab

fn gitlab_fixture() -> Value {
    json!([
        {
            "iid": 4, "title": "Draft: Add thing", "description": "desc",
            "state": "opened", "draft": true,
            "author": {"username": "tanuki", "name": "Tanuki", "avatar_url": "https://g/a.png"},
            "source_branch": "feat", "target_branch": "main",
            "source_project_id": 11, "target_project_id": 11,
            "web_url": "https://gitlab.com/grp/sub/app/-/merge_requests/4",
            "created_at": "2024-02-01T00:00:00Z", "updated_at": "2024-02-02T00:00:00Z"
        },
        {
            "iid": 3, "title": "Merged one", "description": null, "state": "merged",
            "work_in_progress": false,
            "author": {"username": "x", "name": "", "avatar_url": null},
            "source_branch": "a", "target_branch": "main",
            "source_project_id": 99, "target_project_id": 11,
            "web_url": "https://gitlab.com/grp/sub/app/-/merge_requests/3"
        },
        {
            "iid": 2, "title": "Closed", "state": "closed",
            "source_branch": "b", "target_branch": "main",
            "web_url": "https://gitlab.com/grp/sub/app/-/merge_requests/2"
        }
    ])
}

#[test]
fn gitlab_parses_a_listing() {
    let prs = parse_all(&GitLab, &gitlab_fixture());
    assert_eq!(prs[0].number, 4);
    assert_eq!(prs[0].state, PrState::Open);
    assert!(prs[0].draft);
    // The "Draft:" prefix is shown as a badge, not in the title.
    assert_eq!(prs[0].title, "Add thing");
    assert!(prs[0].same_repo);
    let a = prs[0].author.as_ref().unwrap();
    assert_eq!(a.username, "tanuki");
    assert_eq!(a.display_name, "Tanuki");
    assert_eq!(prs[1].state, PrState::Merged);
    assert!(!prs[1].same_repo);
    assert_eq!(prs[1].author.as_ref().unwrap().display_name, "x");
    assert_eq!(prs[2].state, PrState::Closed);
    assert!(prs[2].same_repo);
}

#[test]
fn gitlab_encodes_the_project_id() {
    let r = repo(ProviderKind::Gitlab, "grp/sub/app");
    let req = GitLab.pr_list_request(&r, PrFilter::Open, 1, 50);
    assert_eq!(req.path, "/projects/grp%2Fsub%2Fapp/merge_requests");
    assert!(req.query.contains(&("state".into(), "opened".into())));
    let req = GitLab.pr_list_request(&r, PrFilter::All, 3, 50);
    assert!(req.query.contains(&("state".into(), "all".into())));
    assert!(req.query.contains(&("page".into(), "3".into())));
    assert_eq!(
        GitLab.pr_detail_path(&r, 4),
        "/projects/grp%2Fsub%2Fapp/merge_requests/4"
    );
    assert_eq!(GitLab.repo_path(&r), "/projects/grp%2Fsub%2Fapp");
}

#[test]
fn gitlab_create_prefixes_drafts() {
    let r = repo(ProviderKind::Gitlab, "g/a");
    let (path, body) = GitLab.pr_create_request(&r, &new_pr(true));
    assert_eq!(path, "/projects/g%2Fa/merge_requests");
    assert_eq!(
        body,
        json!({"source_branch":"feat","target_branch":"main","title":"Draft: T","description":"b"})
    );
    let (_, body) = GitLab.pr_create_request(&r, &new_pr(false));
    assert_eq!(body["title"], "T");
}

#[test]
fn gitlab_explains_errors() {
    assert_eq!(
        GitLab
            .error_message(&json!({"message":["Another open merge request already exists"]}))
            .as_deref(),
        Some("Another open merge request already exists")
    );
    assert_eq!(
        GitLab
            .error_message(&json!({"message":{"base":["bad"]}}))
            .as_deref(),
        Some("bad")
    );
    assert_eq!(
        GitLab
            .error_message(&json!({"message":"404 Project Not Found"}))
            .as_deref(),
        Some("404 Project Not Found")
    );
    assert_eq!(
        GitLab
            .parse_default_branch(&json!({"default_branch":"main"}))
            .as_deref(),
        Some("main")
    );
}

// --------------------------------------------------------------- bitbucket

fn bitbucket_fixture() -> Value {
    json!({
        "pagelen": 50, "next": "https://api.bitbucket.org/2.0/x?page=2",
        "values": [
            {
                "id": 21, "title": "BB change", "description": "text",
                "state": "OPEN", "draft": false,
                "author": {"nickname": "bob", "display_name": "Bob B",
                    "links": {"avatar": {"href": "https://bb/a.png"}}},
                "source": {"branch": {"name": "feat/y"},
                    "repository": {"full_name": "fork/proj"}},
                "destination": {"branch": {"name": "main"},
                    "repository": {"full_name": "ws/proj"}},
                "created_on": "2024-03-01T00:00:00+00:00",
                "updated_on": "2024-03-02T00:00:00+00:00",
                "links": {"html": {"href": "https://bitbucket.org/ws/proj/pull-requests/21"}}
            },
            {
                "id": 20, "title": "Same repo", "state": "MERGED", "draft": true,
                "source": {"branch": {"name": "b"}, "repository": {"full_name": "ws/proj"}},
                "destination": {"branch": {"name": "main"},
                    "repository": {"full_name": "ws/proj"}},
                "links": {"html": {"href": "https://bitbucket.org/ws/proj/pull-requests/20"}}
            },
            {
                "id": 19, "title": "Declined", "state": "DECLINED",
                "source": {"branch": {"name": "c"}, "repository": null},
                "destination": {"branch": {"name": "main"},
                    "repository": {"full_name": "ws/proj"}},
                "links": {"html": {"href": "https://bitbucket.org/ws/proj/pull-requests/19"}}
            }
        ]
    })
}

#[test]
fn bitbucket_parses_a_listing() {
    let page = bitbucket_fixture();
    let prs = parse_all(&Bitbucket, &page);
    assert_eq!(prs[0].number, 21);
    assert_eq!(prs[0].state, PrState::Open);
    assert!(!prs[0].same_repo);
    assert_eq!(
        prs[0].source_clone_url.as_deref(),
        Some("https://bitbucket.org/fork/proj.git")
    );
    let a = prs[0].author.as_ref().unwrap();
    assert_eq!(a.username, "bob");
    assert_eq!(a.display_name, "Bob B");
    assert_eq!(a.avatar_url.as_deref(), Some("https://bb/a.png"));
    assert_eq!(prs[0].source_branch, "feat/y");
    assert_eq!(prs[1].state, PrState::Merged);
    assert!(prs[1].same_repo);
    assert!(prs[1].draft);
    assert_eq!(prs[2].state, PrState::Closed);
    assert_eq!(prs[2].source_repo, None);
    assert_eq!(prs[2].source_clone_url, None);
    assert!(Bitbucket.has_more(&page, 3, 50));
    assert!(Bitbucket.pr_items(&json!([])).is_err());
}

#[test]
fn bitbucket_builds_requests() {
    let r = repo(ProviderKind::Bitbucket, "ws/proj");
    let req = Bitbucket.pr_list_request(&r, PrFilter::Closed, 1, 50);
    assert_eq!(req.path, "/repositories/ws/proj/pullrequests");
    let states: Vec<&str> = req
        .query
        .iter()
        .filter(|(k, _)| k == "state")
        .map(|(_, v)| v.as_str())
        .collect();
    assert_eq!(states, ["DECLINED", "SUPERSEDED"]);
    let req = Bitbucket.pr_list_request(&r, PrFilter::All, 1, 50);
    assert_eq!(req.query.iter().filter(|(k, _)| k == "state").count(), 4);
    let (path, body) = Bitbucket.pr_create_request(&r, &new_pr(true));
    assert_eq!(path, "/repositories/ws/proj/pullrequests");
    assert_eq!(
        body,
        json!({
            "title": "T", "description": "b", "draft": true,
            "source": {"branch": {"name": "feat"}},
            "destination": {"branch": {"name": "main"}}
        })
    );
    assert_eq!(
        Bitbucket.pr_detail_path(&r, 3),
        "/repositories/ws/proj/pullrequests/3"
    );
}

#[test]
fn bitbucket_explains_errors() {
    assert_eq!(
        Bitbucket
            .error_message(&json!({"type":"error","error":{"message":"Branch not found"}}))
            .as_deref(),
        Some("Branch not found")
    );
    assert_eq!(
        Bitbucket
            .parse_default_branch(&json!({"mainbranch":{"name":"develop"}}))
            .as_deref(),
        Some("develop")
    );
    assert_eq!(Bitbucket.parse_default_branch(&json!({})), None);
}

// ------------------------------------------------------------- error kinds

#[test]
fn maps_http_statuses_in_repository_context() {
    let m = |code, detail: Option<&str>| {
        map_status(
            &GitHub,
            "github.com",
            code,
            ErrorContext::Repo,
            detail.map(str::to_string),
        )
    };
    assert!(matches!(m(401, None), AppError::InvalidToken(_)));
    assert!(matches!(m(403, None), AppError::InsufficientScopes(_)));
    assert!(matches!(m(404, None), AppError::NotFound(_)));
    assert!(matches!(m(429, None), AppError::Network(_)));
    assert!(matches!(m(500, None), AppError::Network(_)));
    let AppError::Other(msg) = m(422, Some("already exists")) else {
        panic!("expected the provider message");
    };
    assert_eq!(msg, "already exists");
    // Account checks keep treating 404 as a wrong host.
    assert!(matches!(
        map_status(&GitHub, "h", 404, ErrorContext::Host, None),
        AppError::HostUnreachable(_)
    ));
}
