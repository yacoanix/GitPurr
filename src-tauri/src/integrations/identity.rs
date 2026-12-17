//! Commit identity of a hosting account: the e-mail candidates a provider knows for it, the
//! identity chosen for commits, and the check of a repository against it.
//!
//! Git never links `user.name` / `user.email` to the account used to push, so the account keeps
//! its own [`AccountIdentity`] and repositories are compared against it. Parsing is pure so it
//! can be tested from fixtures; only [`fetch_account_emails`] talks to the network.

use serde::Serialize;
use serde_json::Value;

use super::{
    Account, AccountIdentity, ErrorContext, ProviderKind, Secret, bool_field, get, str_field,
};
use crate::error::{AppError, AppResult};

/// One e-mail address an account could sign commits with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountEmail {
    pub email: String,
    pub primary: bool,
    pub verified: bool,
    /// The provider's privacy address (`...@users.noreply.<host>`).
    pub noreply: bool,
}

impl AccountEmail {
    fn new(email: &str, primary: bool, verified: bool) -> Self {
        let email = email.trim().to_string();
        let noreply = email.to_ascii_lowercase().contains("@users.noreply.");
        Self {
            email,
            primary,
            verified,
            noreply,
        }
    }
}

/// Adds a candidate unless the address (case-insensitive) is already there; a later duplicate
/// can still upgrade the flags of the first one.
fn push_unique(list: &mut Vec<AccountEmail>, candidate: AccountEmail) {
    if !candidate.email.contains('@') {
        return;
    }
    match list
        .iter_mut()
        .find(|e| e.email.eq_ignore_ascii_case(&candidate.email))
    {
        Some(existing) => {
            existing.primary |= candidate.primary;
            existing.verified |= candidate.verified;
        }
        None => list.push(candidate),
    }
}

/// Best first: primary verified, other verified, privacy addresses, unverified last. The sort is
/// stable, so the provider's own order breaks ties.
fn rank(e: &AccountEmail) -> u8 {
    match (e.verified, e.primary, e.noreply) {
        (true, true, _) => 0,
        (true, false, false) => 1,
        (true, false, true) => 2,
        (false, ..) => 3,
    }
}

fn ranked(mut list: Vec<AccountEmail>) -> Vec<AccountEmail> {
    list.sort_by_key(rank);
    list
}

/// GitHub: the public e-mail of `/user`, the addresses of `/user/emails` (when the token may read
/// them) and the privacy address. Only github.com is known to use `users.noreply.github.com`.
pub fn github_emails(user: &Value, list: Option<&Value>, host: &str) -> Vec<AccountEmail> {
    let mut out = Vec::new();
    if let Some(items) = list.and_then(Value::as_array) {
        for item in items {
            if let Some(email) = str_field(item, "email") {
                push_unique(
                    &mut out,
                    AccountEmail::new(
                        &email,
                        bool_field(item, "primary"),
                        bool_field(item, "verified"),
                    ),
                );
            }
        }
    }
    if let Some(email) = str_field(user, "email") {
        // The public address is shown on the profile: GitHub only lets verified ones be public.
        push_unique(&mut out, AccountEmail::new(&email, false, true));
    }
    let login = str_field(user, "login");
    let id = user.get("id").and_then(Value::as_u64);
    if let (true, Some(id), Some(login)) = (host == "github.com", id, login) {
        let noreply = format!("{id}+{login}@users.noreply.github.com");
        push_unique(&mut out, AccountEmail::new(&noreply, false, true));
    }
    ranked(out)
}

/// GitLab: `commit_email` (the one GitLab itself uses for web commits), the main and the public
/// e-mail, and the privacy address on gitlab.com.
pub fn gitlab_emails(user: &Value, host: &str) -> Vec<AccountEmail> {
    let mut out = Vec::new();
    if let Some(email) = str_field(user, "commit_email") {
        push_unique(&mut out, AccountEmail::new(&email, true, true));
    }
    for key in ["email", "public_email"] {
        if let Some(email) = str_field(user, key) {
            push_unique(&mut out, AccountEmail::new(&email, false, true));
        }
    }
    let id = user.get("id").and_then(Value::as_u64);
    let username = str_field(user, "username");
    if let (true, Some(id), Some(username)) = (host == "gitlab.com", id, username) {
        let noreply = format!("{id}-{username}@users.noreply.gitlab.com");
        push_unique(&mut out, AccountEmail::new(&noreply, false, true));
    }
    ranked(out)
}

/// Bitbucket: `/user/emails` (paged `values`) plus the Atlassian e-mail token accounts sign in
/// with.
pub fn bitbucket_emails(list: Option<&Value>, auth_user: Option<&str>) -> Vec<AccountEmail> {
    let mut out = Vec::new();
    if let Some(items) = list.and_then(|l| l.get("values")).and_then(Value::as_array) {
        for item in items {
            if let Some(email) = str_field(item, "email") {
                push_unique(
                    &mut out,
                    AccountEmail::new(
                        &email,
                        bool_field(item, "is_primary"),
                        bool_field(item, "is_confirmed"),
                    ),
                );
            }
        }
    }
    if let Some(email) = auth_user.filter(|u| u.contains('@')) {
        push_unique(&mut out, AccountEmail::new(email, false, true));
    }
    ranked(out)
}

/// E-mail candidates of an account, best first. The user call is required; the calls that need
/// extra permissions (GitHub `user:email`, Bitbucket `email`) are optional and their failure
/// only means fewer candidates.
pub fn fetch_account_emails(account: &Account, secret: &Secret) -> AppResult<Vec<AccountEmail>> {
    let provider = account.provider.implementation();
    let host = account.host.as_str();
    let call = |path: &str| get(provider, host, secret, path, &[], ErrorContext::Host);
    match account.provider {
        ProviderKind::Github => {
            let user = call("/user")?;
            let list = call("/user/emails").ok();
            Ok(github_emails(
                &user.json,
                list.as_ref().map(|r| &r.json),
                host,
            ))
        }
        ProviderKind::Gitlab => Ok(gitlab_emails(&call("/user")?.json, host)),
        ProviderKind::Bitbucket => {
            let list = call("/user/emails").ok();
            Ok(bitbucket_emails(
                list.as_ref().map(|r| &r.json),
                secret.auth_user(),
            ))
        }
    }
}

/// The identity new accounts start with: the display name and the best verified address.
pub fn default_identity(
    display_name: &str,
    username: &str,
    emails: &[AccountEmail],
) -> Option<AccountIdentity> {
    let email = emails.iter().find(|e| e.verified)?;
    let name = if display_name.trim().is_empty() {
        username
    } else {
        display_name
    };
    Some(AccountIdentity {
        name: name.trim().to_string(),
        email: email.email.clone(),
    })
}

/// Trims and checks an identity the same way git identities are checked when written.
pub fn validate_identity(identity: AccountIdentity) -> AppResult<AccountIdentity> {
    let name = identity.name.trim().to_string();
    let email = identity.email.trim().to_string();
    if name.is_empty() || email.is_empty() || !email.contains('@') {
        return Err(AppError::Other(
            "name and a valid email are required".into(),
        ));
    }
    Ok(AccountIdentity { name, email })
}

/// Whether commits signed as `effective` satisfy the account's `expected` identity: only the
/// e-mail counts (names are free text), compared case-insensitively. No expectation always
/// matches.
pub fn identity_matches(expected: Option<&AccountIdentity>, effective_email: Option<&str>) -> bool {
    match expected {
        None => true,
        Some(exp) => {
            effective_email.is_some_and(|e| e.trim().eq_ignore_ascii_case(exp.email.trim()))
        }
    }
}

/// `@login · host`, as shown to the user.
pub fn account_label(account: &Account) -> String {
    format!("@{} · {}", account.username, account.host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn emails(list: &[AccountEmail]) -> Vec<&str> {
        list.iter().map(|e| e.email.as_str()).collect()
    }

    #[test]
    fn github_orders_primary_then_verified_then_noreply_then_unverified() {
        let user = json!({"login": "ada", "id": 42, "email": "public@ada.dev"});
        let list = json!([
            {"email": "old@x.dev", "primary": false, "verified": false},
            {"email": "42+ada@users.noreply.github.com", "primary": false, "verified": true},
            {"email": "Main@ada.dev", "primary": true, "verified": true},
            {"email": "other@ada.dev", "primary": false, "verified": true},
        ]);
        let got = github_emails(&user, Some(&list), "github.com");
        assert_eq!(
            emails(&got),
            [
                "Main@ada.dev",
                "other@ada.dev",
                "public@ada.dev",
                "42+ada@users.noreply.github.com",
                "old@x.dev",
            ]
        );
        assert!(got[0].primary && !got[0].noreply);
        assert!(got[3].noreply);
        assert!(!got[4].verified);
    }

    #[test]
    fn github_without_email_scope_still_offers_public_and_noreply() {
        let user = json!({"login": "ada", "id": 42, "email": null});
        let got = github_emails(&user, None, "github.com");
        assert_eq!(emails(&got), ["42+ada@users.noreply.github.com"]);
        let user = json!({"login": "ada", "id": 42, "email": "a@ada.dev"});
        assert_eq!(
            emails(&github_emails(&user, None, "github.com")),
            ["a@ada.dev", "42+ada@users.noreply.github.com"]
        );
    }

    #[test]
    fn github_enterprise_gets_no_guessed_noreply() {
        let user = json!({"login": "ada", "id": 42, "email": "a@corp.example"});
        assert_eq!(
            emails(&github_emails(&user, None, "ghe.corp.example")),
            ["a@corp.example"]
        );
    }

    #[test]
    fn duplicate_addresses_collapse_case_insensitively() {
        let user = json!({"login": "ada", "id": 1, "email": "ADA@ada.dev"});
        let list = json!([{"email": "ada@ada.dev", "primary": true, "verified": true}]);
        let got = github_emails(&user, Some(&list), "ghe.example");
        assert_eq!(got.len(), 1);
        assert!(got[0].primary);
    }

    #[test]
    fn gitlab_lists_commit_email_first_and_dedupes() {
        let user = json!({
            "id": 7, "username": "bob", "commit_email": "bob@work.dev",
            "email": "bob@personal.dev", "public_email": "bob@personal.dev"
        });
        let got = gitlab_emails(&user, "gitlab.com");
        assert_eq!(
            emails(&got),
            [
                "bob@work.dev",
                "bob@personal.dev",
                "7-bob@users.noreply.gitlab.com"
            ]
        );
        assert!(got[0].primary);
        let selfhosted = gitlab_emails(&user, "git.corp");
        assert_eq!(selfhosted.len(), 2);
        assert!(gitlab_emails(&json!({}), "gitlab.com").is_empty());
    }

    #[test]
    fn bitbucket_merges_listed_and_login_addresses() {
        let list = json!({"values": [
            {"email": "pending@x.dev", "is_primary": false, "is_confirmed": false},
            {"email": "me@x.dev", "is_primary": true, "is_confirmed": true},
        ]});
        let got = bitbucket_emails(Some(&list), Some("login@x.dev"));
        assert_eq!(emails(&got), ["me@x.dev", "login@x.dev", "pending@x.dev"]);
        assert_eq!(
            emails(&bitbucket_emails(None, Some("login@x.dev"))),
            ["login@x.dev"]
        );
        assert!(bitbucket_emails(None, Some("not-an-email")).is_empty());
        assert!(bitbucket_emails(None, None).is_empty());
    }

    #[test]
    fn default_identity_takes_first_verified_address() {
        let list = vec![
            AccountEmail::new("a@x.dev", false, false),
            AccountEmail::new("b@x.dev", false, true),
        ];
        let id = default_identity("Ada L.", "ada", &list).unwrap();
        assert_eq!((id.name.as_str(), id.email.as_str()), ("Ada L.", "b@x.dev"));
        let id = default_identity(" ", "ada", &list).unwrap();
        assert_eq!(id.name, "ada");
        assert!(default_identity("Ada", "ada", &list[..1]).is_none());
        assert!(default_identity("Ada", "ada", &[]).is_none());
    }

    #[test]
    fn identities_are_trimmed_and_validated() {
        let ok = validate_identity(AccountIdentity {
            name: " Ada ".into(),
            email: " a@b.c ".into(),
        })
        .unwrap();
        assert_eq!((ok.name.as_str(), ok.email.as_str()), ("Ada", "a@b.c"));
        for (n, e) in [("", "a@b.c"), ("Ada", ""), ("Ada", "nope")] {
            assert!(
                validate_identity(AccountIdentity {
                    name: n.into(),
                    email: e.into()
                })
                .is_err()
            );
        }
    }

    #[test]
    fn matching_compares_emails_only_and_ignores_case() {
        let exp = AccountIdentity {
            name: "Ada Lovelace".into(),
            email: "Ada@Work.example".into(),
        };
        assert!(identity_matches(None, None));
        assert!(identity_matches(None, Some("x@y.z")));
        assert!(identity_matches(Some(&exp), Some("ada@work.example")));
        assert!(!identity_matches(Some(&exp), Some("ada@example.dev")));
        assert!(!identity_matches(Some(&exp), None));
    }
}
