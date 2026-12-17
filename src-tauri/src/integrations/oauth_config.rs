//! Per-provider OAuth settings. Adding a provider means a client id constant and one more arm in
//! [`config_for`]; the device flow lives in [`super::oauth`] and the authorization code flow
//! with a loopback redirect (Bitbucket) in [`super::oauth_authcode`].
//!
//! Device flow providers need no client secret. Bitbucket does, see the note below.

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

/// Client id of the GitPurr OAuth consumer on Bitbucket Cloud. Overridable with
/// `GITPURR_BITBUCKET_CLIENT_ID`; if empty, signing in is disabled.
pub const BITBUCKET_OAUTH_CLIENT_ID: &str = match option_env!("GITPURR_BITBUCKET_CLIENT_ID") {
    Some(id) => id,
    None => "MZLtRoy8kgXm9hI05Qol2wf1MLCdPfe2",
};

/// Client secret of the GitPurr OAuth consumer on Bitbucket Cloud. It is NOT confidential:
/// Bitbucket requires it on the token endpoint, but a desktop app cannot keep a secret, so it
/// ships with the open source code (same practice as Git Credential Manager). It only
/// identifies the app; it grants no access to any account. Overridable with
/// `GITPURR_BITBUCKET_CLIENT_SECRET`. It is never logged nor included in error messages.
pub const BITBUCKET_OAUTH_CLIENT_SECRET: &str = match option_env!("GITPURR_BITBUCKET_CLIENT_SECRET")
{
    Some(secret) => secret,
    None => "ATOAcpQtSGkFmXTsAYdOWsQk3UQHsu9iLb1_t-sRLp4omhGZRFTJjQshYHK4LHUfcnGP7D21135A",
};

/// Port of the loopback redirect registered with Bitbucket (`http://127.0.0.1:47823/callback`).
pub const LOOPBACK_PORT: u16 = 47823;

/// Where the user manages (and can revoke) the authorized apps.
const GITHUB_APPS_URL: &str = "https://github.com/settings/applications";
const GITLAB_APPS_URL: &str = "https://gitlab.com/-/user_settings/applications";
const BITBUCKET_APPS_URL: &str = "https://bitbucket.org/account/settings/app-authorizations/";

/// How the user authorizes GitPurr.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OAuthFlow {
    /// RFC 8628: the user types a code on the provider page.
    Device,
    /// RFC 6749 + PKCE with a loopback redirect (RFC 8252).
    AuthCode,
}

/// What the sign-in needs to talk to one provider.
#[derive(Clone, PartialEq, Eq)]
pub struct OAuthConfig {
    pub flow: OAuthFlow,
    pub client_id: String,
    /// Only for providers whose token endpoint requires it (Bitbucket). Not confidential.
    pub client_secret: Option<String>,
    /// Page where the user authorizes (authorization code flow).
    pub authorize_url: String,
    pub device_code_url: String,
    pub token_url: String,
    /// Space separated scopes requested at sign-in.
    pub scopes: String,
    /// Page where the user can revoke the authorization (we cannot do it without a secret).
    pub revoke_url: String,
}

impl std::fmt::Debug for OAuthConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OAuthConfig")
            .field("flow", &self.flow)
            .field("client_id", &self.client_id)
            .field(
                "client_secret",
                &self.client_secret.as_ref().map(|_| "<hidden>"),
            )
            .field("token_url", &self.token_url)
            .finish_non_exhaustive()
    }
}

/// OAuth settings of `provider` on `host`, or `None` when signing in is not available there
/// (self-hosted instances, or no client id configured).
pub fn config_for(provider: ProviderKind, host: &str) -> Option<OAuthConfig> {
    match provider {
        ProviderKind::Github if host == "github.com" => github_config(GITHUB_OAUTH_CLIENT_ID),
        ProviderKind::Gitlab if host == "gitlab.com" => gitlab_config(GITLAB_OAUTH_CLIENT_ID),
        ProviderKind::Bitbucket if host == "bitbucket.org" => {
            bitbucket_config(BITBUCKET_OAUTH_CLIENT_ID, BITBUCKET_OAUTH_CLIENT_SECRET)
        }
        _ => None,
    }
}

fn bitbucket_config(client_id: &str, client_secret: &str) -> Option<OAuthConfig> {
    if client_id.trim().is_empty() || client_secret.trim().is_empty() {
        return None;
    }
    Some(OAuthConfig {
        flow: OAuthFlow::AuthCode,
        client_id: client_id.trim().to_string(),
        client_secret: Some(client_secret.trim().to_string()),
        authorize_url: "https://bitbucket.org/site/oauth2/authorize".into(),
        device_code_url: String::new(),
        token_url: "https://bitbucket.org/site/oauth2/access_token".into(),
        // Bitbucket scopes are fixed on the consumer, not requested.
        scopes: String::new(),
        revoke_url: BITBUCKET_APPS_URL.into(),
    })
}

fn gitlab_config(client_id: &str) -> Option<OAuthConfig> {
    if client_id.trim().is_empty() {
        return None;
    }
    Some(OAuthConfig {
        flow: OAuthFlow::Device,
        client_id: client_id.trim().to_string(),
        client_secret: None,
        authorize_url: String::new(),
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
        flow: OAuthFlow::Device,
        client_id: client_id.trim().to_string(),
        client_secret: None,
        authorize_url: String::new(),
        device_code_url: "https://github.com/login/device/code".into(),
        token_url: "https://github.com/login/oauth/access_token".into(),
        scopes: "repo read:user read:org user:email".into(),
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
        assert_eq!(cfg.scopes, "repo read:user read:org user:email");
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
    fn bitbucket_config_uses_the_auth_code_endpoints() {
        assert!(bitbucket_config("", "s").is_none());
        assert!(bitbucket_config("id", " ").is_none());
        let cfg = bitbucket_config("id", "sec").unwrap();
        assert_eq!(cfg.flow, OAuthFlow::AuthCode);
        assert_eq!(
            cfg.token_url,
            "https://bitbucket.org/site/oauth2/access_token"
        );
        assert_eq!(cfg.client_secret.as_deref(), Some("sec"));
        assert_eq!(cfg.revoke_url, BITBUCKET_APPS_URL);
    }

    #[test]
    fn debug_output_hides_the_client_secret() {
        let cfg = bitbucket_config("id", "super-secret").unwrap();
        assert!(!format!("{cfg:?}").contains("super-secret"));
    }

    #[test]
    fn only_the_public_hosts_qualify() {
        assert!(config_for(ProviderKind::Gitlab, "gitlab.com").is_some());
        assert!(config_for(ProviderKind::Gitlab, "git.corp").is_none());
        assert!(config_for(ProviderKind::Bitbucket, "bitbucket.org").is_some());
        assert!(config_for(ProviderKind::Bitbucket, "bb.corp").is_none());
        assert!(config_for(ProviderKind::Github, "ghe.corp").is_none());
        assert!(config_for(ProviderKind::Github, "github.com").is_some());
    }
}
