//! Anonymous reads of public repositories and detection of a spent request quota.

use super::github::GitHub;
use super::pullrequest::anonymous_error;
use super::{AppError, ErrorContext, classify_failure, rate_limit_hit};

fn headers(pairs: &[(&'static str, &'static str)]) -> reqwest::header::HeaderMap {
    let mut map = reqwest::header::HeaderMap::new();
    for (k, v) in pairs {
        map.insert(*k, reqwest::header::HeaderValue::from_static(v));
    }
    map
}

#[test]
fn detects_a_spent_rate_limit() {
    let spent = headers(&[("x-ratelimit-remaining", "0")]);
    assert!(rate_limit_hit(403, &spent));
    assert!(rate_limit_hit(429, &headers(&[])));
    // A plain 403 (private repository, missing scope) is not a quota problem.
    assert!(!rate_limit_hit(403, &headers(&[])));
    assert!(!rate_limit_hit(
        403,
        &headers(&[("x-ratelimit-remaining", "42")])
    ));
    assert!(!rate_limit_hit(404, &spent));
}

#[test]
fn a_spent_quota_is_not_reported_as_missing_permissions() {
    let spent = headers(&[("x-ratelimit-remaining", "0")]);
    let err = classify_failure(&GitHub, "github.com", 403, &spent, ErrorContext::Repo, None);
    assert!(matches!(err, AppError::RateLimited(_)));
    let err = classify_failure(
        &GitHub,
        "github.com",
        403,
        &headers(&[]),
        ErrorContext::Repo,
        None,
    );
    assert!(matches!(err, AppError::InsufficientScopes(_)));
}

#[test]
fn failed_anonymous_reads_ask_for_an_account_except_for_quotas() {
    for err in [
        AppError::InvalidToken("x".into()),
        AppError::InsufficientScopes("x".into()),
        AppError::NotFound("x".into()),
    ] {
        assert!(matches!(anonymous_error(err), AppError::NoAccount(_)));
    }
    assert!(matches!(
        anonymous_error(AppError::RateLimited("x".into())),
        AppError::RateLimited(_)
    ));
    assert!(matches!(
        anonymous_error(AppError::Network("x".into())),
        AppError::Network(_)
    ));
}
