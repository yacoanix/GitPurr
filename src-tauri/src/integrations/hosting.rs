//! Maps the remotes of a repository to its repository on a hosting provider.

use serde::Serialize;

use super::{Account, ProviderKind};

/// Where a remote URL points to: host and repository path (`owner/repo`, GitLab subgroups give
/// `group/sub/repo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoLocation {
    /// Lowercase host. HTTP(S) URLs keep their port; the port of an SSH URL is not a web port
    /// and is dropped.
    pub host: String,
    pub path: String,
}

impl RepoLocation {
    pub fn owner(&self) -> &str {
        self.path.rsplit_once('/').map_or("", |(o, _)| o)
    }

    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or("")
    }
}

fn clean_path(raw: &str) -> Option<String> {
    let path = raw
        .trim()
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let segments: Vec<&str> = path.split('/').collect();
    if segments.len() < 2
        || segments
            .iter()
            .any(|s| s.is_empty() || *s == "." || *s == "..")
    {
        return None;
    }
    Some(path.to_string())
}

/// Parses HTTPS, `ssh://` and scp-like (`git@host:owner/repo.git`) remote URLs. Local paths and
/// URLs without an `owner/repo` path give `None`.
pub fn parse_remote_url(url: &str) -> Option<RepoLocation> {
    let url = url.trim();
    if let Some((scheme, rest)) = url.split_once("://") {
        let scheme = scheme.to_ascii_lowercase();
        let keeps_port = match scheme.as_str() {
            "http" | "https" => true,
            "ssh" | "git" | "git+ssh" | "ssh+git" => false,
            _ => return None,
        };
        let (authority, path) = rest.split_once('/')?;
        let hostport = authority.rsplit('@').next()?;
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (hostport, None),
        };
        if host.is_empty() || host.contains(['[', ']']) {
            return None;
        }
        if port.is_some_and(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) {
            return None;
        }
        let host = match (keeps_port, port) {
            (true, Some(p)) => format!("{host}:{p}"),
            _ => host.to_string(),
        };
        return Some(RepoLocation {
            host: host.to_ascii_lowercase(),
            path: clean_path(path)?,
        });
    }
    let (left, path) = url.split_once(':')?;
    let host = left.rsplit('@').next()?;
    // A single letter is a Windows drive (`C:\repo`), not a host.
    if host.len() < 2 || host.contains(['/', '\\', ' ']) {
        return None;
    }
    Some(RepoLocation {
        host: host.to_ascii_lowercase(),
        path: clean_path(path)?,
    })
}

/// Lowercase `host/path` that identifies a hosting repository across its HTTPS and SSH URLs
/// (ports are dropped: an SSH port is not the web one).
pub fn location_key(url: &str) -> Option<String> {
    let loc = parse_remote_url(url)?;
    Some(format!("{}/{}", without_port(&loc.host), loc.path).to_lowercase())
}

/// Provider of the public cloud hosts that need no account to be recognised.
pub fn provider_of_known_host(host: &str) -> Option<ProviderKind> {
    [
        ProviderKind::Github,
        ProviderKind::Gitlab,
        ProviderKind::Bitbucket,
    ]
    .into_iter()
    .find(|k| k.default_host() == host)
}

fn without_port(host: &str) -> &str {
    host.rsplit_once(':').map_or(host, |(h, _)| h)
}

/// Hosting repository of a Git repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostingInfo {
    pub provider: ProviderKind,
    pub host: String,
    /// `owner/repo` (with subgroups for GitLab).
    pub path: String,
    pub owner: String,
    pub name: String,
    pub web_url: String,
    /// Git remote the repository was found through.
    pub remote: String,
    /// Account that will be used for API calls, `None` when no account is connected for the host.
    pub account_id: Option<String>,
    /// Several accounts live on the host and nothing says which one owns the repository: the
    /// account above is only a guess (the default).
    #[serde(skip)]
    pub ambiguous: bool,
}

/// Local git config key that binds a repository to an account id.
pub const BINDING_KEY: &str = "gitpurr.account";

/// The account the user bound this repository to (local config only).
pub fn read_binding(repo: &git2::Repository) -> Option<String> {
    repo.config()
        .ok()?
        .open_level(git2::ConfigLevel::Local)
        .ok()?
        .get_string(BINDING_KEY)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Outcome of choosing the account of a repository on a host.
#[derive(Debug, Clone, Copy)]
pub struct AccountPick<'a> {
    pub account: Option<&'a Account>,
    pub ambiguous: bool,
}

pub fn same_host(a: &str, b: &str) -> bool {
    a == b || without_port(a) == without_port(b)
}

/// The account of a repository whose remote is on `host`: the bound one (when it still exists
/// on that host), then the user named in an HTTP(S) URL, then the default, then the first. With
/// several candidates and none of the first two, the pick is flagged as ambiguous.
pub fn pick_account<'a>(
    accounts: &'a [Account],
    host: &str,
    provider: Option<ProviderKind>,
    url_user: Option<&str>,
    binding: Option<&str>,
) -> AccountPick<'a> {
    let matching: Vec<&Account> = accounts
        .iter()
        .filter(|a| same_host(&a.host, host) && provider.is_none_or(|p| a.provider == p))
        .collect();
    let by_binding = binding.and_then(|id| matching.iter().find(|a| a.id == id));
    let by_user =
        url_user.and_then(|u| matching.iter().find(|a| a.username.eq_ignore_ascii_case(u)));
    let decided = by_binding.or(by_user);
    let account = decided
        .or_else(|| matching.iter().find(|a| a.is_default))
        .or(matching.first())
        .copied();
    AccountPick {
        account,
        ambiguous: decided.is_none() && matching.len() > 1,
    }
}

/// Picks the hosting repository from `remotes` (`(name, url)`): `origin` first, then the remote
/// the current branch tracks, then the others by name. A remote only counts when its host is a
/// known cloud host or a host with a connected account.
pub fn resolve(
    remotes: &[(String, String)],
    upstream_remote: Option<&str>,
    accounts: &[Account],
    binding: Option<&str>,
) -> Option<HostingInfo> {
    let mut ordered: Vec<&(String, String)> = Vec::new();
    let mut push = |name: &str| {
        if let Some(r) = remotes.iter().find(|r| r.0 == name)
            && !ordered.iter().any(|o| o.0 == r.0)
        {
            ordered.push(r);
        }
    };
    push("origin");
    if let Some(up) = upstream_remote {
        push(up);
    }
    let mut rest: Vec<&str> = remotes.iter().map(|r| r.0.as_str()).collect();
    rest.sort_unstable();
    for name in rest {
        push(name);
    }
    ordered.into_iter().find_map(|(name, url)| {
        let loc = parse_remote_url(url)?;
        let known = provider_of_known_host(&loc.host);
        let url_user = super::git_auth::parse_https_url(url).and_then(|(_, u)| u);
        let pick = pick_account(accounts, &loc.host, known, url_user.as_deref(), binding);
        let account = pick.account;
        let provider = known.or(account.map(|a| a.provider))?;
        let host = account.map_or_else(|| loc.host.clone(), |a| a.host.clone());
        Some(HostingInfo {
            provider,
            web_url: format!("https://{host}/{}", loc.path),
            host,
            owner: loc.owner().to_string(),
            name: loc.name().to_string(),
            path: loc.path,
            remote: name.clone(),
            account_id: account.map(|a| a.id.clone()),
            ambiguous: pick.ambiguous,
        })
    })
}

/// Whether reads may go out without credentials: no account is connected and the repository is
/// on a public cloud host (self-hosted instances stay account-only).
pub fn anonymous_read_allowed(info: &HostingInfo) -> bool {
    info.account_id.is_none() && provider_of_known_host(&info.host) == Some(info.provider)
}

/// Remotes of a repository (`(name, fetch url)`) and the remote its current branch tracks.
pub struct RemoteSet {
    pub remotes: Vec<(String, String)>,
    pub upstream: Option<String>,
    /// Account id the repository is bound to, see [`BINDING_KEY`].
    pub binding: Option<String>,
}

pub fn read_remotes(path: &str) -> crate::error::AppResult<RemoteSet> {
    let repo = git2::Repository::open(path)?;
    let mut remotes = Vec::new();
    for name in repo.remotes()?.iter().flatten().flatten() {
        let remote = repo.find_remote(name)?;
        if let Ok(url) = remote.url() {
            remotes.push((name.to_string(), url.to_string()));
        }
    }
    let upstream = repo
        .head()
        .ok()
        .filter(|h| h.is_branch())
        .and_then(|h| h.shorthand().ok().map(str::to_string))
        .and_then(|b| {
            repo.config()
                .ok()?
                .get_string(&format!("branch.{b}.remote"))
                .ok()
        })
        .filter(|r| r != ".");
    let binding = read_binding(&repo);
    Ok(RemoteSet {
        remotes,
        upstream,
        binding,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::integrations::AuthKind;

    fn loc(url: &str) -> Option<(String, String)> {
        parse_remote_url(url).map(|l| (l.host, l.path))
    }

    fn pair(host: &str, path: &str) -> Option<(String, String)> {
        Some((host.to_string(), path.to_string()))
    }

    #[test]
    fn parses_https() {
        assert_eq!(
            loc("https://github.com/octo/hello.git"),
            pair("github.com", "octo/hello")
        );
        assert_eq!(
            loc("https://user:tok@GitHub.com/octo/hello/"),
            pair("github.com", "octo/hello")
        );
        assert_eq!(
            loc("https://git.corp:8443/a/b"),
            pair("git.corp:8443", "a/b")
        );
        assert_eq!(
            loc("https://gitlab.com/grp/sub/deep/repo.git"),
            pair("gitlab.com", "grp/sub/deep/repo")
        );
        assert_eq!(
            loc("https://bob@bitbucket.org/ws/repo.git"),
            pair("bitbucket.org", "ws/repo")
        );
    }

    #[test]
    fn keys_match_across_protocols() {
        let https = location_key("https://github.com/Octo/Hello.git");
        assert_eq!(https.as_deref(), Some("github.com/octo/hello"));
        assert_eq!(https, location_key("git@github.com:octo/hello.git"));
        assert_eq!(https, location_key("ssh://git@github.com:22/octo/hello"));
        assert_eq!(
            location_key("https://git.corp:8443/a/b").as_deref(),
            Some("git.corp/a/b")
        );
        assert_eq!(location_key("C:\\work\\repo"), None);
    }

    #[test]
    fn parses_ssh() {
        assert_eq!(
            loc("git@github.com:octo/hello.git"),
            pair("github.com", "octo/hello")
        );
        assert_eq!(
            loc("git@gitlab.com:grp/sub/repo.git"),
            pair("gitlab.com", "grp/sub/repo")
        );
        assert_eq!(
            loc("ssh://git@git.corp:2222/owner/repo.git"),
            pair("git.corp", "owner/repo")
        );
        assert_eq!(
            loc("ssh://git@github.com/octo/hello"),
            pair("github.com", "octo/hello")
        );
        assert_eq!(
            loc("github.com:octo/hello.git"),
            pair("github.com", "octo/hello")
        );
    }

    #[test]
    fn rejects_non_hosting_urls() {
        for bad in [
            "",
            "/srv/git/repo.git",
            "./repo",
            "C:\\repos\\x",
            "C:/repos/x",
            "file:///srv/repo.git",
            "https://github.com/onlyone",
            "https://github.com/",
            "https://host:port/a/b",
            "git@host:single",
            "git@host:a//b",
            "https:///a/b",
        ] {
            assert_eq!(parse_remote_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn splits_owner_and_name() {
        let l = parse_remote_url("git@gitlab.com:grp/sub/repo.git").unwrap();
        assert_eq!(l.owner(), "grp/sub");
        assert_eq!(l.name(), "repo");
    }

    fn acct(provider: ProviderKind, host: &str, user: &str, default: bool) -> Account {
        Account {
            id: format!("{}:{host}:{user}", provider.as_str()),
            provider,
            host: host.into(),
            username: user.into(),
            display_name: user.into(),
            avatar_url: None,
            created_at: 0,
            use_for_git: false,
            is_default: default,
            auth_kind: AuthKind::Token,
            needs_reauth: false,
            commit_identity: None,
        }
    }

    fn remotes(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(n, u)| (n.to_string(), u.to_string()))
            .collect()
    }

    #[test]
    fn prefers_origin_then_upstream_then_others() {
        let r = remotes(&[
            ("zed", "https://gitlab.com/z/z.git"),
            ("up", "https://bitbucket.org/ws/up.git"),
            ("origin", "https://github.com/o/o.git"),
        ]);
        assert_eq!(resolve(&r, Some("up"), &[], None).unwrap().remote, "origin");
        let r = remotes(&[
            ("zed", "https://gitlab.com/z/z.git"),
            ("up", "https://bitbucket.org/ws/up.git"),
        ]);
        assert_eq!(resolve(&r, Some("up"), &[], None).unwrap().remote, "up");
        assert_eq!(resolve(&r, None, &[], None).unwrap().remote, "up");
        // origin is not a hosting URL: fall through to the next candidate.
        let r = remotes(&[("origin", "/srv/x.git"), ("b", "git@github.com:o/r.git")]);
        assert_eq!(resolve(&r, None, &[], None).unwrap().remote, "b");
        assert!(resolve(&remotes(&[("origin", "/srv/x.git")]), None, &[], None).is_none());
        assert!(resolve(&[], None, &[], None).is_none());
    }

    #[test]
    fn known_hosts_work_without_accounts() {
        let r = remotes(&[("origin", "git@github.com:octo/hello.git")]);
        let info = resolve(&r, None, &[], None).unwrap();
        assert_eq!(info.provider, ProviderKind::Github);
        assert_eq!(info.web_url, "https://github.com/octo/hello");
        assert_eq!(info.owner, "octo");
        assert_eq!(info.name, "hello");
        assert_eq!(info.account_id, None);
    }

    #[test]
    fn self_hosted_hosts_need_an_account() {
        let r = remotes(&[("origin", "ssh://git@git.corp:2222/team/app.git")]);
        assert!(resolve(&r, None, &[], None).is_none());
        let accounts = vec![acct(ProviderKind::Gitlab, "git.corp:8443", "me", false)];
        let info = resolve(&r, None, &accounts, None).unwrap();
        assert_eq!(info.provider, ProviderKind::Gitlab);
        // The account host carries the web port; the SSH port does not.
        assert_eq!(info.host, "git.corp:8443");
        assert_eq!(info.web_url, "https://git.corp:8443/team/app");
        assert_eq!(info.account_id.as_deref(), Some("gitlab:git.corp:8443:me"));
    }

    #[test]
    fn default_account_is_preferred_on_the_host() {
        let accounts = vec![
            acct(ProviderKind::Github, "github.com", "alice", false),
            acct(ProviderKind::Github, "github.com", "bob", true),
            acct(ProviderKind::Gitlab, "gitlab.com", "carol", true),
        ];
        let r = remotes(&[("origin", "git@github.com:o/r.git")]);
        let info = resolve(&r, None, &accounts, None).unwrap();
        assert_eq!(info.account_id.as_deref(), Some("github:github.com:bob"));
        let r = remotes(&[("origin", "https://gitlab.com/g/r.git")]);
        let info = resolve(&r, None, &accounts, None).unwrap();
        assert_eq!(info.account_id.as_deref(), Some("gitlab:gitlab.com:carol"));
        // No account for the host of the remote: still recognised, without account.
        let r = remotes(&[("origin", "https://bitbucket.org/w/r.git")]);
        assert_eq!(resolve(&r, None, &accounts, None).unwrap().account_id, None);
    }

    fn id<'a>(p: AccountPick<'a>) -> Option<&'a str> {
        p.account.map(|a| a.username.as_str())
    }

    #[test]
    fn account_choice_order_is_binding_then_url_user_then_default_then_first() {
        let accounts = vec![
            acct(ProviderKind::Github, "github.com", "alice", false),
            acct(ProviderKind::Github, "github.com", "bob", true),
            acct(ProviderKind::Github, "github.com", "carol", false),
        ];
        let pick = |user: Option<&str>, bound: Option<&str>| {
            pick_account(
                &accounts,
                "github.com",
                Some(ProviderKind::Github),
                user,
                bound,
            )
        };
        let carol = Some("github:github.com:carol");
        assert_eq!(id(pick(Some("alice"), carol)), Some("carol"));
        assert!(!pick(Some("alice"), carol).ambiguous);
        assert_eq!(id(pick(Some("alice"), None)), Some("alice"));
        assert!(!pick(Some("alice"), None).ambiguous);
        // A binding to an account that no longer exists is ignored.
        let gone = Some("github:github.com:gone");
        assert_eq!(id(pick(None, gone)), Some("bob"));
        assert!(pick(None, gone).ambiguous);
        assert_eq!(id(pick(None, None)), Some("bob"));
        // A single account is never ambiguous; neither is no account.
        let one = &accounts[..1];
        let p = pick_account(one, "github.com", None, None, None);
        assert!(!p.ambiguous && p.account.is_some());
        assert!(
            pick_account(&[], "github.com", None, None, None)
                .account
                .is_none()
        );
    }

    #[test]
    fn resolve_applies_the_binding_and_flags_ambiguity() {
        let accounts = vec![
            acct(ProviderKind::Github, "github.com", "alice", false),
            acct(ProviderKind::Github, "github.com", "bob", true),
        ];
        let r = remotes(&[("origin", "git@github.com:o/r.git")]);
        let info = resolve(&r, None, &accounts, None).unwrap();
        assert!(info.ambiguous);
        let bound = resolve(&r, None, &accounts, Some("github:github.com:alice")).unwrap();
        assert_eq!(bound.account_id.as_deref(), Some("github:github.com:alice"));
        assert!(!bound.ambiguous);
        let r = remotes(&[("origin", "https://alice@github.com/o/r.git")]);
        let info = resolve(&r, None, &accounts, None).unwrap();
        assert_eq!(info.account_id.as_deref(), Some("github:github.com:alice"));
        assert!(!info.ambiguous);
    }

    #[test]
    fn the_binding_is_read_from_the_local_config() {
        let fx = crate::git::test_utils::Fixture::new();
        assert_eq!(read_binding(&fx.repo), None);
        fx.repo
            .config()
            .unwrap()
            .open_level(git2::ConfigLevel::Local)
            .unwrap()
            .set_str(BINDING_KEY, " github:github.com:bob ")
            .unwrap();
        assert_eq!(
            read_binding(&fx.repo).as_deref(),
            Some("github:github.com:bob")
        );
        let set = read_remotes(fx.path_str()).unwrap();
        assert_eq!(set.binding.as_deref(), Some("github:github.com:bob"));
    }

    #[test]
    fn anonymous_reads_only_for_public_cloud_hosts_without_account() {
        let cloud = remotes(&[("origin", "https://gitlab.com/g/r.git")]);
        let info = resolve(&cloud, None, &[], None).unwrap();
        assert!(anonymous_read_allowed(&info));
        // With an account connected the account is used instead.
        let accounts = vec![acct(ProviderKind::Gitlab, "gitlab.com", "carol", true)];
        let info = resolve(&cloud, None, &accounts, None).unwrap();
        assert!(!anonymous_read_allowed(&info));
        // Self-hosted instances are account-only, even when the account is for that host.
        let corp = remotes(&[("origin", "https://git.corp/team/app.git")]);
        let accounts = vec![acct(ProviderKind::Gitlab, "git.corp", "me", true)];
        let mut info = resolve(&corp, None, &accounts, None).unwrap();
        info.account_id = None;
        assert!(!anonymous_read_allowed(&info));
    }
}
