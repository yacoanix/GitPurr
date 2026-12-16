use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

/// Single error type for the backend. Serialized to the frontend as `{ kind, message }`.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("git error: {0}")]
    Git(String),
    #[error("{0}")]
    Other(String),
    /// Uncommitted changes block the operation.
    #[error("{0}")]
    DirtyWorktree(String),
    /// A branch cannot be deleted because it has unmerged commits.
    #[error("{0}")]
    NotFullyMerged(String),
    /// Push of a branch that tracks nothing: the UI offers to set an upstream.
    #[error("{0}")]
    NoUpstream(String),
    /// The remote refused a non-fast-forward push.
    #[error("{0}")]
    PushRejected(String),
    /// Pull could not fast-forward and no pull strategy is configured.
    #[error("{0}")]
    PullNeedsStrategy(String),
    /// The remote refused our credentials (or none were available).
    #[error("{0}")]
    Auth(String),
    /// A network command ran into its time limit and was killed.
    #[error("{0}")]
    Timeout(String),
    /// `git stash` found nothing to save.
    #[error("{0}")]
    NothingToStash(String),
    /// The user cancelled a long-running command.
    #[error("{0}")]
    Cancelled(String),
    /// A provider rejected the token of an integration account.
    #[error("{0}")]
    InvalidToken(String),
    /// The token works but lacks the permissions GitPurr needs.
    #[error("{0}")]
    InsufficientScopes(String),
    /// The provider host cannot be reached (DNS, connection, TLS).
    #[error("{0}")]
    HostUnreachable(String),
    /// A provider API call failed for another network or protocol reason.
    #[error("{0}")]
    Network(String),
    /// No connected account matches the host of the repository: the UI offers to connect one.
    #[error("{0}")]
    NoAccount(String),
    /// The provider throttled the requests (for anonymous calls: connect an account to raise it).
    #[error("{0}")]
    RateLimited(String),
    /// The hosting repository or pull request does not exist (or the account cannot see it).
    #[error("{0}")]
    NotFound(String),
    /// The sign-in code expired before the user authorized it.
    #[error("{0}")]
    OAuthExpired(String),
    /// The user denied access on the provider page.
    #[error("{0}")]
    OAuthDenied(String),
    /// The OAuth session expired and cannot be refreshed: the user must sign in again.
    #[error("{0}")]
    OAuthReauth(String),
    /// OAuth sign-in is not configured or not enabled for the provider.
    #[error("{0}")]
    OAuthUnavailable(String),
    /// The fixed loopback port of the browser sign-in is taken by another program.
    #[error("{0}")]
    OAuthPortInUse(String),
    /// The OS keychain is missing or refused access; secrets are never stored elsewhere.
    #[error("{0}")]
    SecretStorage(String),
    /// `index.lock` exists and did not go away: another program is using the repository, or a
    /// crashed git left the lock behind. The UI offers to remove it.
    #[error("git error: {0}")]
    IndexLocked(String),
    /// The AI tool or local model server is not installed or not running.
    #[error("{0}")]
    AiUnavailable(String),
    /// The AI provider answered with nothing usable.
    #[error("{0}")]
    AiEmpty(String),
    /// The AI tool ran as a bare JavaScript runtime instead of the tool: a broken install.
    #[error("{0}")]
    AiBrokenTool(String),
}

impl AppError {
    /// Stable machine-readable identifier for the frontend.
    pub fn kind(&self) -> &'static str {
        match self {
            AppError::Io(_) => "io",
            AppError::Git(_) => "git",
            AppError::Other(_) => "other",
            AppError::DirtyWorktree(_) => "dirtyWorktree",
            AppError::NotFullyMerged(_) => "notFullyMerged",
            AppError::NoUpstream(_) => "noUpstream",
            AppError::PushRejected(_) => "pushRejected",
            AppError::PullNeedsStrategy(_) => "pullNeedsStrategy",
            AppError::Auth(_) => "auth",
            AppError::Timeout(_) => "timeout",
            AppError::NothingToStash(_) => "nothingToStash",
            AppError::Cancelled(_) => "cancelled",
            AppError::InvalidToken(_) => "invalidToken",
            AppError::InsufficientScopes(_) => "insufficientScopes",
            AppError::HostUnreachable(_) => "hostUnreachable",
            AppError::Network(_) => "network",
            AppError::NoAccount(_) => "noAccount",
            AppError::RateLimited(_) => "rateLimited",
            AppError::NotFound(_) => "notFound",
            AppError::SecretStorage(_) => "secretStorage",
            AppError::OAuthExpired(_) => "oauthExpired",
            AppError::OAuthDenied(_) => "oauthDenied",
            AppError::OAuthUnavailable(_) => "oauthUnavailable",
            AppError::OAuthReauth(_) => "oauthReauth",
            AppError::OAuthPortInUse(_) => "oauthPortInUse",
            AppError::IndexLocked(_) => "indexLocked",
            AppError::AiUnavailable(_) => "aiUnavailable",
            AppError::AiEmpty(_) => "aiEmpty",
            AppError::AiBrokenTool(_) => "aiBrokenTool",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let message = self.to_string();
        // Every error that reaches the frontend passes through here: one place to log them.
        if !matches!(self, AppError::Cancelled(_)) {
            crate::diag::warn(&format!("command error [{}]: {message}", self.kind()));
        }
        let mut state = serializer.serialize_struct("AppError", 2)?;
        state.serialize_field("kind", self.kind())?;
        state.serialize_field("message", &message)?;
        state.end()
    }
}

impl From<git2::Error> for AppError {
    fn from(err: git2::Error) -> Self {
        AppError::Git(err.message().to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_kind_and_message() {
        let json = serde_json::to_value(AppError::Git("boom".into())).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "kind": "git", "message": "git error: boom" })
        );
    }
}
