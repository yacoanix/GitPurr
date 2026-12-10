//! OAuth 2.0 Device Authorization Grant (RFC 8628), provider independent: the endpoints and
//! scopes come from [`OAuthConfig`]. The HTTP layer and the clock are injected so the polling
//! state machine can be tested without a network.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

use super::Secret;
use super::oauth_config::{OAuthConfig, OAuthFlow};
use crate::error::{AppError, AppResult};

/// Interval used when the provider does not say one.
const DEFAULT_INTERVAL_SECS: u64 = 5;
/// Extra wait added by every `slow_down` answer.
const SLOW_DOWN_SECS: u64 = 5;
/// Consecutive transport failures tolerated while polling.
const MAX_TRANSPORT_FAILURES: u32 = 3;
const HTTP_TIMEOUT: Duration = Duration::from_secs(20);

/// A device authorization the user has to approve in the browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    /// Same page with the code already filled in, when the provider offers it.
    pub verification_uri_complete: Option<String>,
    pub expires_in: u64,
    pub interval: u64,
}

/// Tokens granted by the provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Unix timestamp in seconds.
    pub expires_at: Option<u64>,
    pub scopes: Vec<String>,
}

impl OAuthTokens {
    pub fn into_secret(self) -> Secret {
        Secret::OAuth {
            access_token: self.access_token,
            refresh_token: self.refresh_token,
            expires_at: self.expires_at,
            scopes: self.scopes,
        }
    }
}

/// One step of the polling loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PollStep {
    Granted(OAuthTokens),
    /// The user has not approved yet.
    Pending,
    /// Polling too fast: wait longer.
    SlowDown,
}

// -------------------------------------------------------------------- parsing

fn str_of(json: &Value, key: &str) -> Option<String> {
    json.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Friendly error of an OAuth `error` code.
pub fn map_error_code(code: &str) -> AppError {
    match code {
        "expired_token" => AppError::OAuthExpired("the sign-in code expired".into()),
        "access_denied" => AppError::OAuthDenied("access was denied".into()),
        "incorrect_client_credentials" | "invalid_client" | "unauthorized_client" => {
            AppError::OAuthUnavailable("the OAuth app is not configured correctly".into())
        }
        "device_flow_disabled" => {
            AppError::OAuthUnavailable("device sign-in is disabled for this OAuth app".into())
        }
        "incorrect_device_code" | "invalid_grant" => {
            AppError::OAuthExpired("the sign-in code is no longer valid".into())
        }
        other => {
            // Only plain OAuth error codes are echoed, never arbitrary provider text.
            let plain =
                other.len() <= 40 && other.chars().all(|c| c.is_ascii_lowercase() || c == '_');
            AppError::Network(format!(
                "sign-in failed ({})",
                if plain { other } else { "unknown" }
            ))
        }
    }
}

/// Reads the answer of the device code endpoint.
pub fn parse_device_code(json: &Value) -> AppResult<DeviceCode> {
    if let Some(code) = str_of(json, "error") {
        return Err(map_error_code(&code));
    }
    let unexpected = || AppError::Network("unexpected answer to the sign-in request".into());
    Ok(DeviceCode {
        device_code: str_of(json, "device_code").ok_or_else(unexpected)?,
        user_code: str_of(json, "user_code").ok_or_else(unexpected)?,
        verification_uri: str_of(json, "verification_uri").ok_or_else(unexpected)?,
        verification_uri_complete: str_of(json, "verification_uri_complete"),
        expires_in: json
            .get("expires_in")
            .and_then(Value::as_u64)
            .unwrap_or(900),
        interval: json
            .get("interval")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_INTERVAL_SECS)
            .max(1),
    })
}

/// Reads one answer of the token endpoint; `now` is the Unix time used for `expires_at`.
pub fn parse_token_response(json: &Value, now: u64) -> AppResult<PollStep> {
    if let Some(code) = str_of(json, "error") {
        return match code.as_str() {
            "authorization_pending" => Ok(PollStep::Pending),
            "slow_down" => Ok(PollStep::SlowDown),
            other => Err(map_error_code(other)),
        };
    }
    let access_token = str_of(json, "access_token")
        .ok_or_else(|| AppError::Network("unexpected answer to the sign-in request".into()))?;
    // GitHub and GitLab say `scope`, Bitbucket `scopes`.
    let scopes = json
        .get("scope")
        .or_else(|| json.get("scopes"))
        .and_then(Value::as_str)
        .map(|s| {
            s.split([',', ' '])
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Ok(PollStep::Granted(OAuthTokens {
        access_token,
        refresh_token: str_of(json, "refresh_token"),
        expires_at: json
            .get("expires_in")
            .and_then(Value::as_u64)
            .map(|secs| now.saturating_add(secs)),
        scopes,
    }))
}

// ----------------------------------------------------------------------- http

/// POST of a JSON body answered with JSON. Providers report OAuth errors in the body, so the
/// body is returned whatever the status is.
pub trait JsonPost {
    fn post_json(&self, url: &str, body: &Value) -> AppResult<Value>;
}

/// The real network.
pub struct ReqwestPost;

impl JsonPost for ReqwestPost {
    fn post_json(&self, url: &str, body: &Value) -> AppResult<Value> {
        let client = reqwest::blocking::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .user_agent(concat!("GitPurr/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| AppError::Network("could not start the HTTP client".into()))?;
        let resp = client
            .post(url)
            .header("Accept", "application/json")
            .json(body)
            .send()
            .map_err(|e| {
                if e.is_timeout() {
                    AppError::HostUnreachable("the provider did not answer in time".into())
                } else if e.is_connect() {
                    AppError::HostUnreachable("cannot reach the provider".into())
                } else {
                    AppError::Network("the sign-in request failed".into())
                }
            })?;
        let status = resp.status();
        resp.json::<Value>().map_err(|_| {
            AppError::Network(format!(
                "the provider answered with HTTP {}",
                status.as_u16()
            ))
        })
    }
}

/// Asks the provider for a device code.
pub fn request_device_code(http: &dyn JsonPost, cfg: &OAuthConfig) -> AppResult<DeviceCode> {
    let body = json!({ "client_id": cfg.client_id, "scope": cfg.scopes });
    parse_device_code(&http.post_json(&cfg.device_code_url, &body)?)
}

/// Exchanges the refresh token of `secret` for new tokens. Providers that rotate refresh tokens
/// (GitLab) send a new one, which replaces the old; otherwise the old one is kept. A refused
/// refresh token means the user has to sign in again.
pub fn refresh_secret(
    http: &dyn JsonPost,
    cfg: &OAuthConfig,
    secret: &Secret,
    now: u64,
) -> AppResult<Secret> {
    let Secret::OAuth {
        refresh_token: Some(old),
        scopes,
        ..
    } = secret
    else {
        return Err(AppError::OAuthReauth(
            "the session cannot be refreshed".into(),
        ));
    };
    let body = json!({
        "client_id": cfg.client_id,
        "grant_type": "refresh_token",
        "refresh_token": old,
    });
    let answer = http.post_json(&cfg.token_url, &body)?;
    apply_refresh(&answer, old, scopes, now)
}

/// Turns the answer of a refresh request into the new secret (shared by every flow).
pub(super) fn apply_refresh(
    answer: &Value,
    old: &str,
    scopes: &[String],
    now: u64,
) -> AppResult<Secret> {
    if let Some(code) = str_of(answer, "error") {
        return Err(match code.as_str() {
            "invalid_grant" | "invalid_token" | "expired_token" | "access_denied" => {
                AppError::OAuthReauth("the session expired, sign in again".into())
            }
            other => map_error_code(other),
        });
    }
    match parse_token_response(answer, now)? {
        PollStep::Granted(mut tokens) => {
            if tokens.refresh_token.is_none() {
                tokens.refresh_token = Some(old.to_string());
            }
            if tokens.scopes.is_empty() {
                tokens.scopes = scopes.to_vec();
            }
            Ok(tokens.into_secret())
        }
        _ => Err(AppError::Network(
            "unexpected answer to the refresh request".into(),
        )),
    }
}

// -------------------------------------------------------------------- polling

/// Polls the token endpoint until the user approves, denies, the code expires or `cancel` is
/// set. `sleep` waits for the given duration (it should return early when `cancel` is set) and
/// `now` is the Unix time; both are injected for the tests. Time spent is accounted from the
/// waits themselves, so the expiry does not depend on a real clock.
pub fn poll_for_token(
    http: &dyn JsonPost,
    cfg: &OAuthConfig,
    code: &DeviceCode,
    cancel: &AtomicBool,
    sleep: &mut dyn FnMut(Duration),
    now: &dyn Fn() -> u64,
) -> AppResult<OAuthTokens> {
    let cancelled = || AppError::Cancelled("sign-in cancelled".into());
    let body = json!({
        "client_id": cfg.client_id,
        "device_code": code.device_code,
        "grant_type": "urn:ietf:params:oauth:grant-type:device_code",
    });
    let mut interval = code.interval.max(1);
    let mut waited = 0u64;
    let mut failures = 0u32;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(cancelled());
        }
        sleep(Duration::from_secs(interval));
        waited += interval;
        if cancel.load(Ordering::SeqCst) {
            return Err(cancelled());
        }
        if waited > code.expires_in {
            return Err(map_error_code("expired_token"));
        }
        let answer = match http.post_json(&cfg.token_url, &body) {
            Ok(json) => {
                failures = 0;
                json
            }
            Err(e) => {
                failures += 1;
                if failures >= MAX_TRANSPORT_FAILURES {
                    return Err(e);
                }
                continue;
            }
        };
        match parse_token_response(&answer, now())? {
            PollStep::Granted(tokens) => return Ok(tokens),
            PollStep::Pending => {}
            PollStep::SlowDown => interval += SLOW_DOWN_SECS,
        }
    }
}

/// Sleeps `total`, waking up often to notice a cancellation.
pub fn cancellable_sleep(cancel: &AtomicBool, total: Duration) {
    let slice = Duration::from_millis(200);
    let mut left = total;
    while !left.is_zero() && !cancel.load(Ordering::SeqCst) {
        let step = left.min(slice);
        std::thread::sleep(step);
        left -= step;
    }
}

// ------------------------------------------------------------------- sessions

/// What a pending sign-in is waiting for.
#[derive(Clone)]
pub enum SessionFlow {
    Device(DeviceCode),
    AuthCode(super::oauth_authcode::AuthCodeSession),
}

/// A sign-in waiting for the user. The device code and the PKCE verifier never leave the backend.
#[derive(Clone)]
pub struct Session {
    pub provider: super::ProviderKind,
    pub host: String,
    pub config: OAuthConfig,
    pub flow: SessionFlow,
    pub cancel: Arc<AtomicBool>,
}

/// What the frontend shows while the user authorizes.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCodeInfo {
    pub session_id: String,
    pub flow: OAuthFlow,
    /// Empty in the browser (authorization code) flow, which has no code to type.
    pub user_code: String,
    /// Page to open: the one with the code filled in when the provider offers it, or the
    /// authorization page of the browser flow.
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

/// Sign-ins in flight, by session id.
#[derive(Clone, Default)]
pub struct OAuthSessions {
    map: Arc<Mutex<HashMap<String, Session>>>,
    counter: Arc<AtomicU64>,
}

impl OAuthSessions {
    pub fn start(
        &self,
        provider: super::ProviderKind,
        host: &str,
        cfg: OAuthConfig,
        code: DeviceCode,
    ) -> (String, DeviceCodeInfo) {
        let info = DeviceCodeInfo {
            session_id: String::new(),
            flow: OAuthFlow::Device,
            user_code: code.user_code.clone(),
            verification_uri: code
                .verification_uri_complete
                .clone()
                .unwrap_or_else(|| code.verification_uri.clone()),
            expires_in: code.expires_in,
            interval: code.interval,
        };
        self.insert(provider, host, cfg, SessionFlow::Device(code), info)
    }

    /// Registers a browser sign-in whose loopback listener is already bound.
    pub fn start_auth_code(
        &self,
        provider: super::ProviderKind,
        host: &str,
        cfg: OAuthConfig,
        auth: super::oauth_authcode::AuthCodeSession,
    ) -> (String, DeviceCodeInfo) {
        let info = DeviceCodeInfo {
            session_id: String::new(),
            flow: OAuthFlow::AuthCode,
            user_code: String::new(),
            verification_uri: auth.authorize_url.clone(),
            expires_in: super::oauth_authcode::CALLBACK_TIMEOUT.as_secs(),
            interval: 0,
        };
        self.insert(provider, host, cfg, SessionFlow::AuthCode(auth), info)
    }

    fn insert(
        &self,
        provider: super::ProviderKind,
        host: &str,
        cfg: OAuthConfig,
        flow: SessionFlow,
        mut info: DeviceCodeInfo,
    ) -> (String, DeviceCodeInfo) {
        let id = format!("oauth-{}", self.counter.fetch_add(1, Ordering::SeqCst));
        info.session_id = id.clone();
        let session = Session {
            provider,
            host: host.to_string(),
            config: cfg,
            flow,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        if let Ok(mut map) = self.map.lock() {
            map.insert(id.clone(), session);
        }
        (id, info)
    }

    pub fn get(&self, id: &str) -> Option<Session> {
        self.map.lock().ok().and_then(|m| m.get(id).cloned())
    }

    pub fn finish(&self, id: &str) {
        if let Ok(mut map) = self.map.lock() {
            map.remove(id);
        }
    }

    /// Asks the sign-in `id` to stop; false when it is unknown.
    pub fn cancel(&self, id: &str) -> bool {
        match self.get(id) {
            Some(s) => {
                s.cancel.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    fn cfg() -> OAuthConfig {
        OAuthConfig {
            flow: OAuthFlow::Device,
            client_secret: None,
            authorize_url: String::new(),
            client_id: "cid".into(),
            device_code_url: "https://example.test/device".into(),
            token_url: "https://example.test/token".into(),
            scopes: "repo".into(),
            revoke_url: "https://example.test/revoke".into(),
        }
    }

    fn code(expires_in: u64, interval: u64) -> DeviceCode {
        DeviceCode {
            device_code: "dc".into(),
            user_code: "ABCD-1234".into(),
            verification_uri: "https://example.test/verify".into(),
            verification_uri_complete: None,
            expires_in,
            interval,
        }
    }

    fn oauth_secret(refresh: Option<&str>) -> Secret {
        Secret::OAuth {
            access_token: "old-access".into(),
            refresh_token: refresh.map(str::to_string),
            expires_at: Some(1),
            scopes: vec!["api".into()],
        }
    }

    #[test]
    fn parses_the_gitlab_device_code_and_prefers_the_complete_uri() {
        let parsed = parse_device_code(&json!({
            "device_code": "dc", "user_code": "ABCD1234",
            "verification_uri": "https://gitlab.com/oauth/device",
            "verification_uri_complete": "https://gitlab.com/oauth/device?user_code=ABCD1234",
            "expires_in": 300, "interval": 5
        }))
        .unwrap();
        assert_eq!(parsed.expires_in, 300);
        let sessions = OAuthSessions::default();
        let (_, info) = sessions.start(
            super::super::ProviderKind::Gitlab,
            "gitlab.com",
            cfg(),
            parsed,
        );
        assert_eq!(info.user_code, "ABCD1234");
        assert_eq!(
            info.verification_uri,
            "https://gitlab.com/oauth/device?user_code=ABCD1234"
        );
    }

    #[test]
    fn parses_the_gitlab_token_with_expiry_and_refresh_token() {
        let step = parse_token_response(
            &json!({ "access_token": "a", "token_type": "Bearer", "expires_in": 7200,
                     "refresh_token": "r", "scope": "api read_user", "created_at": 1 }),
            1000,
        )
        .unwrap();
        let PollStep::Granted(t) = step else {
            panic!("not granted")
        };
        assert_eq!(t.expires_at, Some(8200));
        assert_eq!(t.refresh_token.as_deref(), Some("r"));
        assert_eq!(t.scopes, vec!["api", "read_user"]);
    }

    #[test]
    fn refresh_rotates_the_refresh_token() {
        let http = Scripted::new(vec![Ok(json!({
            "access_token": "new-access", "refresh_token": "new-refresh", "expires_in": 7200
        }))]);
        let fresh = refresh_secret(&http, &cfg(), &oauth_secret(Some("old-refresh")), 100).unwrap();
        assert_eq!(
            fresh,
            Secret::OAuth {
                access_token: "new-access".into(),
                refresh_token: Some("new-refresh".into()),
                expires_at: Some(7300),
                scopes: vec!["api".into()],
            }
        );
        assert_eq!(
            http.bodies.borrow()[0],
            json!({ "client_id": "cid", "grant_type": "refresh_token",
                    "refresh_token": "old-refresh" })
        );
    }

    #[test]
    fn refresh_keeps_the_old_refresh_token_when_none_is_sent() {
        let http = Scripted::new(vec![Ok(json!({ "access_token": "n", "expires_in": 60 }))]);
        let fresh = refresh_secret(&http, &cfg(), &oauth_secret(Some("keep")), 0).unwrap();
        let Secret::OAuth { refresh_token, .. } = fresh else {
            panic!("not oauth")
        };
        assert_eq!(refresh_token.as_deref(), Some("keep"));
    }

    #[test]
    fn refresh_failures_ask_for_a_new_sign_in() {
        let http = Scripted::new(vec![err("invalid_grant")]);
        let result = refresh_secret(&http, &cfg(), &oauth_secret(Some("r")), 0);
        assert!(matches!(result, Err(AppError::OAuthReauth(_))));
        let http = Scripted::new(vec![]);
        let result = refresh_secret(&http, &cfg(), &oauth_secret(None), 0);
        assert!(matches!(result, Err(AppError::OAuthReauth(_))));
        assert!(http.bodies.borrow().is_empty());
        let http = Scripted::new(vec![Err(AppError::Network("down".into()))]);
        let result = refresh_secret(&http, &cfg(), &oauth_secret(Some("r")), 0);
        assert!(matches!(result, Err(AppError::Network(_))));
    }

    /// Answers from a script and records the bodies it was asked with.
    struct Scripted {
        answers: RefCell<VecDeque<AppResult<Value>>>,
        bodies: RefCell<Vec<Value>>,
    }

    impl Scripted {
        fn new(answers: Vec<AppResult<Value>>) -> Self {
            Self {
                answers: RefCell::new(answers.into()),
                bodies: RefCell::default(),
            }
        }
    }

    impl JsonPost for Scripted {
        fn post_json(&self, _url: &str, body: &Value) -> AppResult<Value> {
            self.bodies.borrow_mut().push(body.clone());
            self.answers
                .borrow_mut()
                .pop_front()
                .expect("unexpected extra request")
        }
    }

    fn err(code: &str) -> AppResult<Value> {
        Ok(json!({ "error": code }))
    }

    fn run(
        http: &Scripted,
        code: &DeviceCode,
        cancel: &AtomicBool,
        sleeps: &RefCell<Vec<u64>>,
    ) -> AppResult<OAuthTokens> {
        let mut sleep = |d: Duration| sleeps.borrow_mut().push(d.as_secs());
        poll_for_token(http, &cfg(), code, cancel, &mut sleep, &|| 1000)
    }

    #[test]
    fn parses_a_device_code_answer() {
        let parsed = parse_device_code(&json!({
            "device_code": "dc", "user_code": "WDJB-MJHT",
            "verification_uri": "https://github.com/login/device",
            "expires_in": 900, "interval": 5
        }))
        .unwrap();
        assert_eq!(parsed.user_code, "WDJB-MJHT");
        assert_eq!(parsed.expires_in, 900);
        assert_eq!(parsed.interval, 5);
    }

    #[test]
    fn device_code_defaults_and_errors() {
        let parsed = parse_device_code(&json!({
            "device_code": "d", "user_code": "u", "verification_uri": "v"
        }))
        .unwrap();
        assert_eq!((parsed.expires_in, parsed.interval), (900, 5));
        assert!(matches!(
            parse_device_code(&json!({ "user_code": "u" })),
            Err(AppError::Network(_))
        ));
        assert!(matches!(
            parse_device_code(&json!({ "error": "device_flow_disabled" })),
            Err(AppError::OAuthUnavailable(_))
        ));
    }

    #[test]
    fn parses_token_answers() {
        let step = parse_token_response(
            &json!({ "access_token": "gho_x", "token_type": "bearer", "scope": "repo,read:user" }),
            100,
        )
        .unwrap();
        assert_eq!(
            step,
            PollStep::Granted(OAuthTokens {
                access_token: "gho_x".into(),
                refresh_token: None,
                expires_at: None,
                scopes: vec!["repo".into(), "read:user".into()],
            })
        );
        let step = parse_token_response(
            &json!({ "access_token": "a", "refresh_token": "r", "expires_in": 3600, "scope": "" }),
            100,
        )
        .unwrap();
        let PollStep::Granted(t) = step else {
            panic!("not granted")
        };
        assert_eq!(t.refresh_token.as_deref(), Some("r"));
        assert_eq!(t.expires_at, Some(3700));
        assert!(t.scopes.is_empty());
    }

    #[test]
    fn maps_every_documented_error() {
        let step = |c: &str| parse_token_response(&json!({ "error": c }), 0);
        assert_eq!(step("authorization_pending").unwrap(), PollStep::Pending);
        assert_eq!(step("slow_down").unwrap(), PollStep::SlowDown);
        assert!(matches!(
            step("expired_token"),
            Err(AppError::OAuthExpired(_))
        ));
        assert!(matches!(
            step("access_denied"),
            Err(AppError::OAuthDenied(_))
        ));
        for c in ["incorrect_client_credentials", "device_flow_disabled"] {
            assert!(matches!(step(c), Err(AppError::OAuthUnavailable(_))), "{c}");
        }
        assert!(matches!(
            step("incorrect_device_code"),
            Err(AppError::OAuthExpired(_))
        ));
        assert!(matches!(step("weird"), Err(AppError::Network(_))));
        assert!(matches!(
            parse_token_response(&json!({}), 0),
            Err(AppError::Network(_))
        ));
    }

    #[test]
    fn requests_the_code_with_client_id_and_scopes() {
        let http = Scripted::new(vec![Ok(json!({
            "device_code": "d", "user_code": "u", "verification_uri": "v"
        }))]);
        request_device_code(&http, &cfg()).unwrap();
        assert_eq!(
            http.bodies.borrow()[0],
            json!({ "client_id": "cid", "scope": "repo" })
        );
    }

    #[test]
    fn polls_until_granted_respecting_the_interval() {
        let http = Scripted::new(vec![
            err("authorization_pending"),
            err("authorization_pending"),
            Ok(json!({ "access_token": "tok", "scope": "repo" })),
        ]);
        let sleeps = RefCell::default();
        let tokens = run(&http, &code(900, 5), &AtomicBool::new(false), &sleeps).unwrap();
        assert_eq!(tokens.access_token, "tok");
        assert_eq!(*sleeps.borrow(), vec![5, 5, 5]);
        assert_eq!(
            http.bodies.borrow()[0]["grant_type"],
            "urn:ietf:params:oauth:grant-type:device_code"
        );
        assert_eq!(http.bodies.borrow()[0]["device_code"], "dc");
    }

    #[test]
    fn slow_down_adds_five_seconds_permanently() {
        let http = Scripted::new(vec![
            err("slow_down"),
            err("authorization_pending"),
            Ok(json!({ "access_token": "tok" })),
        ]);
        let sleeps = RefCell::default();
        run(&http, &code(900, 5), &AtomicBool::new(false), &sleeps).unwrap();
        assert_eq!(*sleeps.borrow(), vec![5, 10, 10]);
    }

    #[test]
    fn expires_when_the_waits_exceed_the_lifetime() {
        let http = Scripted::new(vec![
            err("authorization_pending"),
            err("authorization_pending"),
        ]);
        let sleeps = RefCell::default();
        let result = run(&http, &code(12, 5), &AtomicBool::new(false), &sleeps);
        assert!(matches!(result, Err(AppError::OAuthExpired(_))));
        assert_eq!(*sleeps.borrow(), vec![5, 5, 5]);
    }

    #[test]
    fn denial_and_server_expiry_stop_polling() {
        let http = Scripted::new(vec![err("access_denied")]);
        let result = run(
            &http,
            &code(900, 5),
            &AtomicBool::new(false),
            &RefCell::default(),
        );
        assert!(matches!(result, Err(AppError::OAuthDenied(_))));
        let http = Scripted::new(vec![err("expired_token")]);
        let result = run(
            &http,
            &code(900, 5),
            &AtomicBool::new(false),
            &RefCell::default(),
        );
        assert!(matches!(result, Err(AppError::OAuthExpired(_))));
    }

    #[test]
    fn cancel_stops_before_any_request() {
        let http = Scripted::new(vec![]);
        let cancel = AtomicBool::new(true);
        let result = run(&http, &code(900, 5), &cancel, &RefCell::default());
        assert!(matches!(result, Err(AppError::Cancelled(_))));
        assert!(http.bodies.borrow().is_empty());
    }

    #[test]
    fn cancel_during_the_wait_skips_the_request() {
        let http = Scripted::new(vec![]);
        let cancel = AtomicBool::new(false);
        let mut sleep = |_: Duration| cancel.store(true, Ordering::SeqCst);
        let result = poll_for_token(&http, &cfg(), &code(900, 5), &cancel, &mut sleep, &|| 0);
        assert!(matches!(result, Err(AppError::Cancelled(_))));
        assert!(http.bodies.borrow().is_empty());
    }

    #[test]
    fn transient_network_failures_are_tolerated_a_few_times() {
        let fail = || Err(AppError::Network("x".into()));
        let http = Scripted::new(vec![fail(), fail(), Ok(json!({ "access_token": "tok" }))]);
        let tokens = run(
            &http,
            &code(900, 5),
            &AtomicBool::new(false),
            &RefCell::default(),
        );
        assert_eq!(tokens.unwrap().access_token, "tok");
        let http = Scripted::new(vec![fail(), fail(), fail()]);
        let result = run(
            &http,
            &code(900, 5),
            &AtomicBool::new(false),
            &RefCell::default(),
        );
        assert!(matches!(result, Err(AppError::Network(_))));
    }

    #[test]
    fn sessions_keep_the_device_code_private_and_cancel() {
        let sessions = OAuthSessions::default();
        let (id, info) = sessions.start(
            super::super::ProviderKind::Github,
            "github.com",
            cfg(),
            code(900, 5),
        );
        assert_eq!(info.user_code, "ABCD-1234");
        assert!(!serde_json::to_string(&info).unwrap().contains("\"dc\""));
        let session = sessions.get(&id).unwrap();
        assert!(!session.cancel.load(Ordering::SeqCst));
        assert!(sessions.cancel(&id));
        assert!(session.cancel.load(Ordering::SeqCst));
        sessions.finish(&id);
        assert!(!sessions.cancel(&id));
        let (second, _) = sessions.start(
            super::super::ProviderKind::Github,
            "github.com",
            cfg(),
            code(1, 1),
        );
        assert_ne!(second, id);
    }

    #[test]
    fn cancellable_sleep_returns_early() {
        let cancel = AtomicBool::new(true);
        let start = std::time::Instant::now();
        cancellable_sleep(&cancel, Duration::from_secs(5));
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
