//! Commit identity of hosting accounts and its check against the repositories they own.

use serde::Serialize;

use super::blocking;
use super::system::{self, Identity};
use crate::error::AppResult;
use crate::git::cli::run_git;
use crate::git::commit::{self, CommitIdentity};
use crate::integrations::hosting::{self, HostingInfo};
use crate::integrations::identity::{self as ident, AccountEmail};
use crate::integrations::store::{self, write_guard};
use crate::integrations::{Account, AccountIdentity};

/// E-mail addresses the account could sign commits with, best first. Addresses the token may not
/// read are left out rather than failing.
#[tauri::command]
pub async fn account_emails(account_id: String) -> AppResult<Vec<AccountEmail>> {
    blocking(move || {
        let store = store::global()?;
        let account = store.get(&account_id)?;
        let secret = store.secret(&account_id)?;
        ident::fetch_account_emails(&account, &secret)
    })
    .await
}

/// Saves (or, with `None`, clears) the identity commits of the account's repositories should use.
#[tauri::command]
pub async fn set_account_identity(
    account_id: String,
    identity: Option<AccountIdentity>,
) -> AppResult<()> {
    blocking(move || {
        let identity = identity.map(ident::validate_identity).transpose()?;
        let _guard = write_guard();
        store::global()?.set_commit_identity(&account_id, identity)
    })
    .await
}

/// An account a repository could belong to.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountCandidate {
    pub account_id: String,
    pub username: String,
    /// `@login · host`.
    pub label: String,
    pub identity: Option<AccountIdentity>,
}

impl AccountCandidate {
    fn of(a: &Account) -> Self {
        Self {
            account_id: a.id.clone(),
            username: a.username.clone(),
            label: ident::account_label(a),
            identity: a.commit_identity.clone(),
        }
    }
}

/// What a repository should commit as, according to the account its remote belongs to, against
/// what git would actually use.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoIdentityStatus {
    /// The account of the repository; `None` when there is none or it is ambiguous.
    pub account_id: Option<String>,
    /// `@login · host` of the account, when there is one.
    pub account_label: Option<String>,
    pub expected: Option<AccountIdentity>,
    /// The identity git resolves for the next commit (local over global).
    pub effective: CommitIdentity,
    /// The repository's own `user.*` values.
    pub local: Identity,
    /// No expectation, or the e-mails agree. Always true while ambiguous.
    pub matches: bool,
    /// Several accounts share the host and nothing says which one owns the repository.
    pub ambiguous: bool,
    /// The account the repository is bound to (`gitpurr.account`), if any.
    pub bound: Option<String>,
    /// Every account on the repository's host (to choose from).
    pub candidates: Vec<AccountCandidate>,
}

/// Builds the status from the hosting repository (when its remote is recognised).
fn status_for(
    info: Option<&HostingInfo>,
    accounts: &[Account],
    binding: Option<String>,
    effective: CommitIdentity,
    local: Identity,
) -> RepoIdentityStatus {
    let ambiguous = info.is_some_and(|i| i.ambiguous);
    let candidates: Vec<AccountCandidate> = info
        .map(|i| {
            accounts
                .iter()
                .filter(|a| a.provider == i.provider && hosting::same_host(&a.host, &i.host))
                .map(AccountCandidate::of)
                .collect()
        })
        .unwrap_or_default();
    let account = if ambiguous {
        None
    } else {
        info.and_then(|i| i.account_id.as_deref())
            .and_then(|id| accounts.iter().find(|a| a.id == id))
    };
    let expected = account.and_then(|a| a.commit_identity.clone());
    let matches = ident::identity_matches(expected.as_ref(), effective.email.as_deref());
    RepoIdentityStatus {
        account_id: account.map(|a| a.id.clone()),
        account_label: account.map(ident::account_label),
        expected,
        effective,
        local,
        matches,
        ambiguous,
        bound: binding.filter(|id| accounts.iter().any(|a| &a.id == id)),
        candidates,
    }
}

fn all_accounts() -> Vec<Account> {
    store::global().map(|s| s.list()).unwrap_or_default()
}

#[tauri::command]
pub async fn repo_identity_status(path: String) -> AppResult<RepoIdentityStatus> {
    blocking(move || {
        let set = hosting::read_remotes(&path)?;
        let accounts = all_accounts();
        let info = hosting::resolve(
            &set.remotes,
            set.upstream.as_deref(),
            &accounts,
            set.binding.as_deref(),
        );
        Ok(status_for(
            info.as_ref(),
            &accounts,
            set.binding,
            commit::commit_identity(&path)?,
            system::identity(&path, "--local"),
        ))
    })
    .await
}

/// The account the repository is bound to, if any.
#[tauri::command]
pub async fn repo_account(path: String) -> AppResult<Option<String>> {
    blocking(move || {
        let repo = git2::Repository::open(&path)?;
        Ok(hosting::read_binding(&repo))
    })
    .await
}

/// Binds the repository to an account (credentials, pull requests and commit identity use it),
/// or with `None` goes back to picking one automatically.
#[tauri::command]
pub async fn set_repo_account(path: String, account_id: Option<String>) -> AppResult<()> {
    blocking(move || match account_id {
        Some(id) => {
            store::global()?.get(&id)?;
            run_git(
                &path,
                &["config", "--local", hosting::BINDING_KEY, &id],
                None,
            )
            .map(|_| ())
        }
        None => {
            let repo = git2::Repository::open(&path)?;
            // `git config --unset` fails (exit 5) on a missing key.
            if hosting::read_binding(&repo).is_some() {
                run_git(
                    &path,
                    &["config", "--local", "--unset", hosting::BINDING_KEY],
                    None,
                )?;
            }
            Ok(())
        }
    })
    .await
}

/// Gives every account without a commit identity its default one (best verified e-mail).
/// Best effort: accounts that cannot be reached or have no usable address are left alone.
/// Returns how many accounts were filled.
#[tauri::command]
pub async fn fill_missing_identities() -> AppResult<u32> {
    blocking(|| {
        let store = store::global()?;
        let mut filled = 0;
        for account in store.list() {
            if account.commit_identity.is_some() || account.needs_reauth {
                continue;
            }
            let Ok(secret) = store.secret(&account.id) else {
                continue;
            };
            let Ok(emails) = ident::fetch_account_emails(&account, &secret) else {
                continue;
            };
            let Some(found) =
                ident::default_identity(&account.display_name, &account.username, &emails)
            else {
                continue;
            };
            let _guard = write_guard();
            // Re-read under the lock: the user may have set one meanwhile.
            if store
                .get(&account.id)
                .is_ok_and(|a| a.commit_identity.is_none())
                && store.set_commit_identity(&account.id, Some(found)).is_ok()
            {
                filled += 1;
            }
        }
        Ok(filled)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::integrations::{AuthKind, ProviderKind};

    fn account(identity: Option<(&str, &str)>) -> Account {
        Account {
            id: "github:github.com:ada".into(),
            provider: ProviderKind::Github,
            host: "github.com".into(),
            username: "ada".into(),
            display_name: "Ada".into(),
            avatar_url: None,
            created_at: 0,
            use_for_git: true,
            is_default: true,
            auth_kind: AuthKind::Token,
            needs_reauth: false,
            commit_identity: identity.map(|(n, e)| AccountIdentity {
                name: n.into(),
                email: e.into(),
            }),
        }
    }

    fn effective(email: Option<&str>) -> CommitIdentity {
        CommitIdentity {
            name: Some("Someone".into()),
            email: email.map(str::to_string),
        }
    }

    fn info(accounts: &[Account], ambiguous: bool, id: Option<&str>) -> HostingInfo {
        HostingInfo {
            provider: ProviderKind::Github,
            host: "github.com".into(),
            path: "o/r".into(),
            owner: "o".into(),
            name: "r".into(),
            web_url: "https://github.com/o/r".into(),
            remote: "origin".into(),
            account_id: id
                .map(str::to_string)
                .or_else(|| accounts.first().map(|a| a.id.clone())),
            ambiguous,
        }
    }

    #[test]
    fn no_account_or_no_identity_never_mismatches() {
        let none = Identity::default();
        let s = status_for(None, &[], None, effective(Some("a@b.c")), none.clone());
        assert!(s.matches && s.account_id.is_none() && s.expected.is_none());
        assert!(!s.ambiguous && s.candidates.is_empty());
        let accounts = vec![account(None)];
        let i = info(&accounts, false, None);
        let s = status_for(Some(&i), &accounts, None, effective(None), none);
        assert!(s.matches);
        assert_eq!(s.account_label.as_deref(), Some("@ada · github.com"));
        assert_eq!(s.candidates.len(), 1);
    }

    #[test]
    fn mismatch_is_decided_by_email_only() {
        let accounts = vec![account(Some(("Ada Lovelace", "ada@work.example")))];
        let i = info(&accounts, false, None);
        let st = |e: CommitIdentity| status_for(Some(&i), &accounts, None, e, Identity::default());
        let same = st(CommitIdentity {
            name: Some("Other Name".into()),
            email: Some("ADA@work.example".into()),
        });
        assert!(same.matches);
        let other = st(effective(Some("ada@example.dev")));
        assert!(!other.matches);
        assert_eq!(other.expected.unwrap().email, "ada@work.example");
        assert!(!st(effective(None)).matches);
    }

    #[test]
    fn an_ambiguous_repository_is_never_a_mismatch_and_lists_the_candidates() {
        let mut second = account(Some(("Ada", "ada@other.example")));
        second.id = "github:github.com:ada2".into();
        second.username = "ada2".into();
        let accounts = vec![account(Some(("Ada", "ada@work.example"))), second];
        let i = info(&accounts, true, None);
        let s = status_for(
            Some(&i),
            &accounts,
            None,
            effective(Some("x@y.z")),
            Identity::default(),
        );
        assert!(s.ambiguous && s.matches);
        assert!(s.account_id.is_none() && s.expected.is_none());
        assert_eq!(
            s.candidates
                .iter()
                .map(|c| c.username.as_str())
                .collect::<Vec<_>>(),
            ["ada", "ada2"]
        );
        // Once bound the repository is checked against its account again.
        let i = info(&accounts, false, Some("github:github.com:ada2"));
        let s = status_for(
            Some(&i),
            &accounts,
            Some("github:github.com:ada2".into()),
            effective(Some("x@y.z")),
            Identity::default(),
        );
        assert!(!s.ambiguous && !s.matches);
        assert_eq!(s.expected.unwrap().email, "ada@other.example");
        assert_eq!(s.bound.as_deref(), Some("github:github.com:ada2"));
        // A binding to a removed account is not reported.
        let s = status_for(
            Some(&i),
            &accounts,
            Some("github:github.com:gone".into()),
            effective(None),
            Identity::default(),
        );
        assert_eq!(s.bound, None);
    }

    #[test]
    fn serializes_for_the_frontend() {
        let accounts = vec![account(Some(("Ada", "a@b.c")))];
        let i = info(&accounts, false, None);
        let v = serde_json::to_value(status_for(
            Some(&i),
            &accounts,
            None,
            effective(Some("x@y.z")),
            Identity::default(),
        ))
        .unwrap();
        assert_eq!(v["accountId"], "github:github.com:ada");
        assert_eq!(v["expected"]["email"], "a@b.c");
        assert_eq!(v["matches"], false);
        assert_eq!(v["ambiguous"], false);
        assert_eq!(v["candidates"][0]["username"], "ada");
    }
}
