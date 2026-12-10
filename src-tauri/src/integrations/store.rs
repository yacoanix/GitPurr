//! Persistence of accounts: metadata as JSON in the app config directory, secrets in the OS
//! keychain behind [`SecretBackend`] (an in-memory one is used by the tests).
//!
//! There is deliberately no plaintext fallback: when the keychain is unavailable, adding an
//! account fails with [`AppError::SecretStorage`].

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use super::{Account, ProviderKind, Secret, UserInfo, account_id};
use crate::error::{AppError, AppResult};
use crate::recent::now_secs;

pub const FILE_NAME: &str = "integrations.json";
const KEYRING_SERVICE: &str = "GitPurr";

/// Where secrets are kept, keyed by account id.
pub trait SecretBackend {
    fn get(&self, id: &str) -> AppResult<Option<Secret>>;
    fn set(&self, id: &str, secret: &Secret) -> AppResult<()>;
    /// Deleting a missing secret is not an error.
    fn delete(&self, id: &str) -> AppResult<()>;
}

/// Windows Credential Manager / macOS Keychain / Linux Secret Service.
pub struct KeyringBackend;

fn keyring_error(err: keyring::Error) -> AppError {
    AppError::SecretStorage(match err {
        keyring::Error::NoStorageAccess(_) | keyring::Error::PlatformFailure(_) => {
            "the system keychain is not available; on Linux install and unlock a Secret Service \
             provider such as GNOME Keyring or KWallet"
                .to_string()
        }
        _ => "the system keychain refused the operation".to_string(),
    })
}

fn entry(id: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, id).map_err(keyring_error)
}

impl SecretBackend for KeyringBackend {
    fn get(&self, id: &str) -> AppResult<Option<Secret>> {
        match entry(id)?.get_password() {
            Ok(raw) => serde_json::from_str(&raw)
                .map(Some)
                .map_err(|_| AppError::SecretStorage("the stored secret is unreadable".into())),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(keyring_error(e)),
        }
    }

    fn set(&self, id: &str, secret: &Secret) -> AppResult<()> {
        let raw = serde_json::to_string(secret)
            .map_err(|_| AppError::SecretStorage("cannot encode the secret".into()))?;
        entry(id)?.set_password(&raw).map_err(keyring_error)
    }

    fn delete(&self, id: &str) -> AppResult<()> {
        match entry(id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(keyring_error(e)),
        }
    }
}

/// Replaces an expired OAuth `secret` of `account` with a refreshed one, saving it. When the
/// provider cannot refresh, the secret is returned as is.
/// The clock and the provider call are injected for the tests.
pub fn refreshed_with<B: SecretBackend>(
    backend: &B,
    account: &Account,
    secret: Secret,
    now: u64,
    refresh: &dyn Fn(&Account, &Secret) -> AppResult<Option<Secret>>,
) -> AppResult<Secret> {
    if !secret.is_expired(now) {
        return Ok(secret);
    }
    match refresh(account, &secret)? {
        Some(fresh) => {
            backend.set(&account.id, &fresh)?;
            Ok(fresh)
        }
        None => Ok(secret),
    }
}

pub struct AccountStore<B: SecretBackend> {
    file: PathBuf,
    backend: B,
}

pub fn load(file: &Path) -> Vec<Account> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(file: &Path, list: &[Account]) -> AppResult<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(list).map_err(|e| AppError::Other(e.to_string()))?;
    std::fs::write(file, json)?;
    Ok(())
}

impl<B: SecretBackend> AccountStore<B> {
    pub fn new(file: PathBuf, backend: B) -> Self {
        Self { file, backend }
    }

    pub fn list(&self) -> Vec<Account> {
        load(&self.file)
    }

    pub fn get(&self, id: &str) -> AppResult<Account> {
        self.list()
            .into_iter()
            .find(|a| a.id == id)
            .ok_or_else(|| AppError::Other(format!("unknown account: {id}")))
    }

    /// The secret of an account; an expired OAuth token is refreshed (and saved) first.
    /// A refresh the provider refuses marks the account as needing a new sign-in.
    pub fn secret(&self, id: &str) -> AppResult<Secret> {
        self.secret_with(id, now_secs(), &|a, s| {
            a.provider.implementation().refresh_oauth(a, s)
        })
    }

    /// [`AccountStore::secret`] with the clock and the provider call injected.
    pub fn secret_with(
        &self,
        id: &str,
        now: u64,
        refresh: &dyn Fn(&Account, &Secret) -> AppResult<Option<Secret>>,
    ) -> AppResult<Secret> {
        let secret = self.backend.get(id)?.ok_or_else(|| {
            AppError::SecretStorage("the token of this account is missing from the keychain".into())
        })?;
        if !secret.is_expired(now) {
            return Ok(secret);
        }
        let account = self.get(id)?;
        match refreshed_with(&self.backend, &account, secret, now, refresh) {
            Err(e @ AppError::OAuthReauth(_)) => {
                self.set_needs_reauth(id, true)?;
                Err(e)
            }
            other => other,
        }
    }

    pub fn set_needs_reauth(&self, id: &str, value: bool) -> AppResult<()> {
        let _guard = write_guard();
        let mut list = self.list();
        if let Some(account) = list.iter_mut().find(|a| a.id == id)
            && account.needs_reauth != value
        {
            account.needs_reauth = value;
            save(&self.file, &list)?;
        }
        Ok(())
    }

    /// Saves (or refreshes) the account of `user` on `host`. The secret is stored first so a
    /// keychain failure leaves no half-created account.
    pub fn add(
        &self,
        provider: ProviderKind,
        host: &str,
        user: &UserInfo,
        secret: &Secret,
    ) -> AppResult<Account> {
        let id = account_id(provider, host, &user.username);
        self.backend.set(&id, secret)?;
        let mut list = self.list();
        let existing = list.iter().position(|a| a.id == id);
        let first_of_host = !list
            .iter()
            .any(|a| a.provider == provider && a.host == host && a.id != id);
        let account = Account {
            id: id.clone(),
            provider,
            host: host.to_string(),
            username: user.username.clone(),
            display_name: user.display_name.clone(),
            avatar_url: user.avatar_url.clone(),
            created_at: existing.map_or_else(now_secs, |i| list[i].created_at),
            use_for_git: existing.is_none_or(|i| list[i].use_for_git),
            is_default: existing.map_or(first_of_host, |i| list[i].is_default || first_of_host),
            auth_kind: secret.auth_kind(),
            needs_reauth: false,
        };
        match existing {
            Some(i) => list[i] = account.clone(),
            None => list.push(account.clone()),
        }
        save(&self.file, &list)?;
        Ok(account)
    }

    /// Removes the account and its keychain entry; another account of the same provider and
    /// host becomes the default when needed.
    pub fn remove(&self, id: &str) -> AppResult<()> {
        let mut list = self.list();
        let Some(pos) = list.iter().position(|a| a.id == id) else {
            return Ok(());
        };
        self.backend.delete(id)?;
        let removed = list.remove(pos);
        if removed.is_default
            && let Some(next) = list
                .iter_mut()
                .find(|a| a.provider == removed.provider && a.host == removed.host)
        {
            next.is_default = true;
        }
        save(&self.file, &list)
    }

    /// Makes `id` the only default of its provider and host.
    pub fn set_default(&self, id: &str) -> AppResult<()> {
        let mut list = self.list();
        let target = list
            .iter()
            .find(|a| a.id == id)
            .map(|a| (a.provider, a.host.clone()))
            .ok_or_else(|| AppError::Other(format!("unknown account: {id}")))?;
        for a in list
            .iter_mut()
            .filter(|a| a.provider == target.0 && a.host == target.1)
        {
            a.is_default = a.id == id;
        }
        save(&self.file, &list)
    }

    pub fn set_use_for_git(&self, id: &str, value: bool) -> AppResult<()> {
        let mut list = self.list();
        let account = list
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or_else(|| AppError::Other(format!("unknown account: {id}")))?;
        account.use_for_git = value;
        save(&self.file, &list)
    }
}

// ------------------------------------------------------------ process-wide

static CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();
static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// Records the app config directory; called once at startup.
pub fn init(config_dir: PathBuf) {
    let _ = CONFIG_DIR.set(config_dir);
}

pub fn global() -> AppResult<AccountStore<KeyringBackend>> {
    let dir = CONFIG_DIR
        .get()
        .ok_or_else(|| AppError::Other("the config directory is not ready".into()))?;
    Ok(AccountStore::new(dir.join(FILE_NAME), KeyringBackend))
}

/// Serializes writers (commands run on several threads).
pub fn write_guard() -> std::sync::MutexGuard<'static, ()> {
    WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::integrations::AuthKind;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    pub struct MemoryBackend {
        pub map: RefCell<HashMap<String, Secret>>,
        pub broken: bool,
    }

    impl SecretBackend for MemoryBackend {
        fn get(&self, id: &str) -> AppResult<Option<Secret>> {
            Ok(self.map.borrow().get(id).cloned())
        }
        fn set(&self, id: &str, secret: &Secret) -> AppResult<()> {
            if self.broken {
                return Err(AppError::SecretStorage("no keychain".into()));
            }
            self.map.borrow_mut().insert(id.into(), secret.clone());
            Ok(())
        }
        fn delete(&self, id: &str) -> AppResult<()> {
            self.map.borrow_mut().remove(id);
            Ok(())
        }
    }

    fn user(name: &str) -> UserInfo {
        UserInfo {
            username: name.into(),
            display_name: format!("{name} display"),
            avatar_url: None,
        }
    }

    fn secret(t: &str) -> Secret {
        Secret::Token {
            token: t.into(),
            auth_user: None,
        }
    }

    fn store(dir: &Path) -> AccountStore<MemoryBackend> {
        AccountStore::new(dir.join("nested").join(FILE_NAME), MemoryBackend::default())
    }

    #[test]
    fn add_round_trips_metadata_and_secret_separately() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        assert!(s.list().is_empty());
        let a = s
            .add(
                ProviderKind::Github,
                "github.com",
                &user("octo"),
                &secret("tok123"),
            )
            .unwrap();
        assert_eq!(a.id, "github:github.com:octo");
        assert!(a.is_default && a.use_for_git);
        assert_eq!(s.list(), vec![a.clone()]);
        assert_eq!(s.secret(&a.id).unwrap(), secret("tok123"));
        let file = std::fs::read_to_string(dir.path().join("nested").join(FILE_NAME)).unwrap();
        assert!(
            !file.contains("tok123"),
            "secrets must not reach the JSON file"
        );
    }

    #[test]
    fn first_account_per_host_is_default_and_removal_promotes_another() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let a = s
            .add(ProviderKind::Gitlab, "gitlab.com", &user("a"), &secret("1"))
            .unwrap();
        let b = s
            .add(ProviderKind::Gitlab, "gitlab.com", &user("b"), &secret("2"))
            .unwrap();
        let other = s
            .add(ProviderKind::Gitlab, "git.corp", &user("c"), &secret("3"))
            .unwrap();
        assert!(a.is_default && !b.is_default && other.is_default);
        s.set_default(&b.id).unwrap();
        let list = s.list();
        assert!(!list[0].is_default && list[1].is_default && list[2].is_default);
        s.remove(&b.id).unwrap();
        let list = s.list();
        assert_eq!(list.len(), 2);
        assert!(list[0].is_default, "promoted after removing the default");
        assert!(s.backend.map.borrow().get(&b.id).is_none());
    }

    #[test]
    fn re_adding_keeps_created_date_and_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let a = s
            .add(
                ProviderKind::Github,
                "github.com",
                &user("octo"),
                &secret("old"),
            )
            .unwrap();
        s.set_use_for_git(&a.id, false).unwrap();
        let again = s
            .add(
                ProviderKind::Github,
                "github.com",
                &user("octo"),
                &secret("new"),
            )
            .unwrap();
        assert_eq!(s.list().len(), 1);
        assert!(!again.use_for_git);
        assert_eq!(again.created_at, a.created_at);
        assert_eq!(s.secret(&a.id).unwrap(), secret("new"));
    }

    #[test]
    fn keychain_failure_creates_no_account() {
        let dir = tempfile::tempdir().unwrap();
        let s = AccountStore::new(
            dir.path().join(FILE_NAME),
            MemoryBackend {
                broken: true,
                ..Default::default()
            },
        );
        let err = s
            .add(ProviderKind::Github, "github.com", &user("x"), &secret("t"))
            .unwrap_err();
        assert!(matches!(err, AppError::SecretStorage(_)));
        assert!(s.list().is_empty());
    }

    #[test]
    fn unknown_ids_are_errors_except_remove() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        assert!(s.set_default("nope").is_err());
        assert!(s.set_use_for_git("nope", true).is_err());
        assert!(s.secret("nope").is_err());
        assert!(s.remove("nope").is_ok());
    }

    #[test]
    fn old_token_secret_json_still_parses() {
        let old = r#"{"type":"token","token":"abc","authUser":null}"#;
        let parsed: Secret = serde_json::from_str(old).unwrap();
        assert_eq!(parsed, secret("abc"));
        assert_eq!(parsed.auth_kind(), AuthKind::Token);
    }

    #[test]
    fn oauth_secret_round_trips_and_exposes_the_access_token() {
        let oauth = Secret::OAuth {
            access_token: "gho_1".into(),
            refresh_token: Some("r".into()),
            expires_at: Some(5000),
            scopes: vec!["repo".into()],
        };
        let raw = serde_json::to_string(&oauth).unwrap();
        assert!(raw.contains(r#""type":"oauth""#));
        assert_eq!(serde_json::from_str::<Secret>(&raw).unwrap(), oauth);
        assert_eq!(oauth.token(), "gho_1");
        assert_eq!(oauth.auth_user(), None);
        assert_eq!(oauth.auth_kind(), AuthKind::Oauth);
        assert!(!oauth.is_expired(1000));
        assert!(oauth.is_expired(4950), "inside the safety margin");
        assert!(!secret("t").is_expired(u64::MAX));
    }

    #[test]
    fn account_metadata_without_auth_kind_defaults_to_token() {
        let old = r#"[{"id":"github:github.com:o","provider":"github","host":"github.com",
            "username":"o","displayName":"O","avatarUrl":null,"createdAt":1,
            "useForGit":true,"isDefault":true}]"#;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE_NAME);
        std::fs::write(&file, old).unwrap();
        assert_eq!(load(&file)[0].auth_kind, AuthKind::Token);
    }

    #[test]
    fn adding_with_an_oauth_secret_marks_the_account() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let oauth = Secret::OAuth {
            access_token: "gho_1".into(),
            refresh_token: None,
            expires_at: None,
            scopes: vec![],
        };
        let a = s
            .add(ProviderKind::Github, "github.com", &user("o"), &oauth)
            .unwrap();
        assert_eq!(a.auth_kind, AuthKind::Oauth);
        assert_eq!(s.secret(&a.id).unwrap(), oauth);
        let again = s
            .add(
                ProviderKind::Github,
                "github.com",
                &user("o"),
                &secret("pat"),
            )
            .unwrap();
        assert_eq!(again.auth_kind, AuthKind::Token);
    }

    #[test]
    fn expired_oauth_without_refresh_support_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let expired = Secret::OAuth {
            access_token: "old".into(),
            refresh_token: Some("r".into()),
            expires_at: Some(1),
            scopes: vec![],
        };
        let a = s
            .add(ProviderKind::Github, "github.com", &user("o"), &expired)
            .unwrap();
        assert_eq!(s.secret(&a.id).unwrap(), expired);
    }

    fn expiring(access: &str, expires_at: u64) -> Secret {
        Secret::OAuth {
            access_token: access.into(),
            refresh_token: Some("r1".into()),
            expires_at: Some(expires_at),
            scopes: vec![],
        }
    }

    #[test]
    fn store_refreshes_inside_the_expiry_margin_and_saves_the_rotation() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let a = s
            .add(
                ProviderKind::Gitlab,
                "gitlab.com",
                &user("o"),
                &expiring("old", 10_000),
            )
            .unwrap();
        let fresh = Secret::OAuth {
            access_token: "new".into(),
            refresh_token: Some("r2".into()),
            expires_at: Some(20_000),
            scopes: vec![],
        };
        let calls = std::cell::Cell::new(0);
        let refresh = |_: &Account, _: &Secret| {
            calls.set(calls.get() + 1);
            Ok(Some(fresh.clone()))
        };
        // Well before the margin: no refresh.
        assert_eq!(
            s.secret_with(&a.id, 1_000, &refresh).unwrap(),
            expiring("old", 10_000)
        );
        assert_eq!(calls.get(), 0);
        // Inside the 60 s margin: refreshed and persisted (rotated refresh token included).
        assert_eq!(s.secret_with(&a.id, 9_950, &refresh).unwrap(), fresh);
        assert_eq!(calls.get(), 1);
        assert_eq!(s.backend.map.borrow().get(&a.id), Some(&fresh));
        assert_eq!(s.secret_with(&a.id, 9_960, &refresh).unwrap(), fresh);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn refused_refresh_marks_the_account_until_it_signs_in_again() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let a = s
            .add(
                ProviderKind::Gitlab,
                "gitlab.com",
                &user("o"),
                &expiring("old", 10),
            )
            .unwrap();
        assert!(!a.needs_reauth);
        let refuse = |_: &Account, _: &Secret| Err(AppError::OAuthReauth("again".into()));
        let err = s.secret_with(&a.id, 100, &refuse).unwrap_err();
        assert!(matches!(err, AppError::OAuthReauth(_)));
        assert!(s.get(&a.id).unwrap().needs_reauth);
        let again = s
            .add(
                ProviderKind::Gitlab,
                "gitlab.com",
                &user("o"),
                &expiring("fresh", 99_999),
            )
            .unwrap();
        assert!(!again.needs_reauth);
        // A network failure leaves the account alone.
        let down = |_: &Account, _: &Secret| Err(AppError::Network("down".into()));
        s.add(
            ProviderKind::Gitlab,
            "gitlab.com",
            &user("o"),
            &expiring("x", 10),
        )
        .unwrap();
        assert!(s.secret_with(&a.id, 100, &down).is_err());
        assert!(!s.get(&a.id).unwrap().needs_reauth);
    }

    #[test]
    fn refreshed_with_keeps_the_secret_when_the_provider_cannot_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let a = s
            .add(
                ProviderKind::Github,
                "github.com",
                &user("o"),
                &expiring("old", 10),
            )
            .unwrap();
        let none = |_: &Account, _: &Secret| Ok(None);
        let kept = refreshed_with(&s.backend, &a, expiring("old", 10), 100, &none).unwrap();
        assert_eq!(kept, expiring("old", 10));
    }

    #[test]
    fn corrupt_file_loads_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE_NAME);
        std::fs::write(&file, "not json").unwrap();
        assert!(load(&file).is_empty());
    }
}
