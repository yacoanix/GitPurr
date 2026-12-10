//! Per-provider OAuth settings. Adding GitLab or Bitbucket means a client id constant and one
//! more arm in [`config_for`]; the device flow itself lives in [`super::oauth`].
//!
//! Only public values live here: the device flow needs no client secret.

use super::ProviderKind;

/// Client id of the GitPurr OAuth App on GitHub (public; the device flow needs no secret). It
/// can be overridden at build time with the `GITPURR_GITHUB_CLIENT_ID` environment variable.
/// If it is empty the "Sign in with GitHub" button is disabled and token auth keeps working.
pub const GITHUB_OAUTH_CLIENT_ID: &str = match option_env!("GITPURR_GITHUB_CLIENT_ID") {
    Some(id) => id,
    None => "Ov23li91CbVPeCRg9w5h",
};

/// Application id of the GitPurr OAuth application on gitlab.com (public, non-confidential, no
/// secret). Overridable with `GITPURR_GITLAB_CLIENT_ID`; if empty, signing in is disabled.
pub const GITLAB_OAUTH_CLIENT_ID: &str = match option_env!("GITPURR_GITLAB_CLIENT_ID") {
    Some(id) => id,
    None => "17427300f669c24e39e0a3e0600a59c797f262bf45ab485ab0a3e62e6cda7948",
};

/// Where the user manages (and can revoke) the authorized apps.
const GITHUB_APPS_URL: &str = "https://github.com/settings/applications";
const GITLAB_APPS_URL: &str = "https://gitlab.com/-/user_settings/applications";

/// What the device flow needs to talk to one provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthConfig {
    pub client_id: String,
    pub device_code_url: String,
    pub token_url: String,
    /// Space separated scopes requested at sign-in.
    pub scopes: String,
    /// Page where the user can revoke the authorization (we cannot do it without a secret).
    pub revoke_url: String,
}

/// OAuth settings of `provider` on `host`, or `None` when signing in is not available there
/// (self-hosted instances, providers without a device flow, or no client id configured).
pub fn config_for(provider: ProviderKind, host: &str) -> Option<OAuthConfig> {
    match provider {
        ProviderKind::Github if host == "github.com" => github_config(GITHUB_OAUTH_CLIENT_ID),
        ProviderKind::Gitlab if host == "gitlab.com" => gitlab_config(GITLAB_OAUTH_CLIENT_ID),
        _ => None,
    }
}

fn gitlab_config(client_id: &str) -> Option<OAuthConfig> {
    if client_id.trim().is_empty() {
        return None;
    }
    Some(OAuthConfig {
        client_id: client_id.trim().to_string(),
        device_code_url: "https://gitlab.com/oauth/authorize_device".into(),
        token_url: "https://gitlab.com/oauth/token".into(),
        scopes: "api read_user read_repository write_repository".into(),
        revoke_url: GITLAB_APPS_URL.into(),
    })
}

fn github_config(client_id: &str) -> Option<OAuthConfig> {
    if client_id.trim().is_empty() {
        return None;
    }
    Some(OAuthConfig {
        client_id: client_id.trim().to_string(),
        device_code_url: "https://github.com/login/device/code".into(),
        token_url: "https://github.com/login/oauth/access_token".into(),
        scopes: "repo read:user read:org".into(),
        revoke_url: GITHUB_APPS_URL.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_client_id_disables_oauth() {
        assert!(github_config("").is_none());
        assert!(github_config("  ").is_none());
    }

    #[test]
    fn github_config_uses_the_device_endpoints() {
        let cfg = github_config("abc").unwrap();
        assert_eq!(cfg.client_id, "abc");
        assert!(cfg.device_code_url.ends_with("/login/device/code"));
        assert!(cfg.token_url.ends_with("/login/oauth/access_token"));
        assert_eq!(cfg.scopes, "repo read:user read:org");
    }

    #[test]
    fn gitlab_config_uses_the_device_endpoints() {
        assert!(gitlab_config("").is_none());
        let cfg = gitlab_config("app").unwrap();
        assert_eq!(
            cfg.device_code_url,
            "https://gitlab.com/oauth/authorize_device"
        );
        assert_eq!(cfg.token_url, "https://gitlab.com/oauth/token");
        assert!(cfg.scopes.contains("write_repository"));
    }

    #[test]
    fn only_the_public_hosts_qualify() {
        assert!(config_for(ProviderKind::Gitlab, "gitlab.com").is_some());
        assert!(config_for(ProviderKind::Gitlab, "git.corp").is_none());
        assert!(config_for(ProviderKind::Bitbucket, "bitbucket.org").is_none());
        assert!(config_for(ProviderKind::Github, "ghe.corp").is_none());
        assert!(config_for(ProviderKind::Github, "github.com").is_some());
    }
}
