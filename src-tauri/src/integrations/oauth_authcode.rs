//! OAuth 2.0 Authorization Code grant with PKCE and a loopback redirect (RFC 6749, 7636, 8252),
//! used by Bitbucket. GitPurr listens once on `127.0.0.1:<port>`, the user authorizes in the
//! browser, the provider redirects to the listener with a `code`, and the code is exchanged for
//! tokens at the token endpoint (HTTP Basic with the client id and secret).
//!
//! The HTTP client is injected ([`FormPost`]) so the exchange can be tested without a network.
//! The client secret is never logged and never part of an error message: every error built
//! here is a fixed text.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::Secret;
use super::oauth::{self, OAuthTokens, PollStep};
use super::oauth_config::OAuthConfig;
use crate::error::{AppError, AppResult};

/// How long the listener waits for the user to authorize.
pub const CALLBACK_TIMEOUT: Duration = Duration::from_secs(300);
/// How often the non-blocking listener is polled (and the cancellation noticed).
const POLL_INTERVAL: Duration = Duration::from_millis(50);
/// Time a browser connection may take to send its request line.
const READ_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_REQUEST: usize = 8192;
const HTTP_TIMEOUT: Duration = Duration::from_secs(20);

/// A browser sign-in in progress: the bound listener plus the secrets of this attempt.
#[derive(Clone)]
pub struct AuthCodeSession {
    listener: Arc<TcpListener>,
    state: String,
    verifier: String,
    /// Page the browser must open.
    pub authorize_url: String,
}

// --------------------------------------------------------------------- crypto

fn random_token() -> AppResult<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| AppError::Other("could not get random data for the sign-in".into()))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// PKCE `code_challenge` (S256) of a verifier.
pub fn code_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

// ------------------------------------------------------------------- encoding

/// Percent-encodes `input` for a query string or a form body (RFC 3986 unreserved are kept).
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Decodes `%XX` escapes and `+`; invalid escapes are kept literally.
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(v) => {
                        out.push(v);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `application/x-www-form-urlencoded` body of `pairs`.
pub fn form_encode(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// `Authorization` header value of HTTP Basic with `user` and `password`.
pub fn basic_auth_header(user: &str, password: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:{password}")))
}

// ------------------------------------------------------------------ authorize

/// Page the user opens to authorize GitPurr.
pub fn authorize_url(cfg: &OAuthConfig, state: &str, challenge: &str) -> String {
    let mut pairs = vec![
        ("client_id", cfg.client_id.as_str()),
        ("response_type", "code"),
        ("state", state),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
    ];
    if !cfg.scopes.is_empty() {
        pairs.push(("scope", cfg.scopes.as_str()));
    }
    format!("{}?{}", cfg.authorize_url, form_encode(&pairs))
}

/// Binds the loopback listener on `port` (`0` picks a free one, for tests) and prepares the
/// authorization page. A busy port fails with `OAuthPortInUse`.
pub fn begin(cfg: &OAuthConfig, port: u16) -> AppResult<AuthCodeSession> {
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| match e.kind() {
        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied => {
            AppError::OAuthPortInUse(format!(
                "port {port} is in use by another program; close it and try again"
            ))
        }
        _ => AppError::Network("could not listen for the sign-in answer".into()),
    })?;
    listener
        .set_nonblocking(true)
        .map_err(|_| AppError::Network("could not listen for the sign-in answer".into()))?;
    let state = random_token()?;
    let verifier = random_token()?;
    let authorize_url = authorize_url(cfg, &state, &code_challenge(&verifier));
    Ok(AuthCodeSession {
        listener: Arc::new(listener),
        state,
        verifier,
        authorize_url,
    })
}

#[cfg(test)]
impl AuthCodeSession {
    /// Port the listener is bound to.
    pub fn port(&self) -> u16 {
        self.listener.local_addr().map(|a| a.port()).unwrap_or(0)
    }
}

// ------------------------------------------------------------------- callback

/// What a request to the loopback listener means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Callback {
    /// The provider sent the authorization code.
    Code(String),
    /// The user (or the provider) refused; carries the OAuth `error` code.
    Failed(String),
    /// A callback whose `state` is not ours: ignored, it may come from another site.
    BadState,
    /// Any other request (favicon, probes).
    Other,
}

/// Reads the request line (`GET /callback?code=..&state=.. HTTP/1.1`).
pub fn parse_callback(request_line: &str, expected_state: &str) -> Callback {
    let mut parts = request_line.split_whitespace();
    if parts.next() != Some("GET") {
        return Callback::Other;
    }
    let Some(target) = parts.next() else {
        return Callback::Other;
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/callback" {
        return Callback::Other;
    }
    let mut code = None;
    let mut error = None;
    let mut state = None;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        match k {
            "code" => code = Some(percent_decode(v)),
            "error" => error = Some(percent_decode(v)),
            "state" => state = Some(percent_decode(v)),
            _ => {}
        }
    }
    if state.as_deref() != Some(expected_state) {
        return Callback::BadState;
    }
    match (code, error) {
        (_, Some(e)) => Callback::Failed(e),
        (Some(c), None) if !c.is_empty() => Callback::Code(c),
        _ => Callback::Failed("invalid_request".into()),
    }
}

const PAGE_OK: &str = "<!doctype html><html><head><meta charset=\"utf-8\"><title>GitPurr</title>\
<style>body{font-family:system-ui,sans-serif;background:#14111f;color:#e8e6f0;display:grid;\
place-items:center;height:100vh;margin:0}main{text-align:center}</style></head><body><main>\
<h1>GitPurr</h1><p>You can close this tab and return to GitPurr.</p>\
<p>Ya puedes cerrar esta pesta&ntilde;a y volver a GitPurr.</p></main></body></html>";

const PAGE_ERROR: &str = "<!doctype html><html><head><meta charset=\"utf-8\"><title>GitPurr</title>\
<style>body{font-family:system-ui,sans-serif;background:#14111f;color:#e8e6f0;display:grid;\
place-items:center;height:100vh;margin:0}main{text-align:center}</style></head><body><main>\
<h1>GitPurr</h1><p>The sign-in was not completed. Return to GitPurr and try again.</p>\
<p>No se complet&oacute; el inicio de sesi&oacute;n. Vuelve a GitPurr e int&eacute;ntalo de nuevo.</p>\
</main></body></html>";

fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

/// First line of the HTTP request on `stream`, if the browser sent one in time.
fn read_request_line(stream: &mut TcpStream) -> Option<String> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(READ_TIMEOUT)).ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while buf.len() < MAX_REQUEST && !buf.contains(&b'\n') {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_string())
}

/// Waits for the browser to come back with the authorization code. Stops with `Cancelled` when
/// `cancel` is set, `OAuthExpired` after `timeout` and `OAuthDenied` when the user refuses.
pub fn wait_for_callback(
    session: &AuthCodeSession,
    cancel: &AtomicBool,
    timeout: Duration,
) -> AppResult<String> {
    let deadline = Instant::now() + timeout;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(AppError::Cancelled("sign-in cancelled".into()));
        }
        if Instant::now() >= deadline {
            return Err(oauth::map_error_code("expired_token"));
        }
        let mut stream = match session.listener.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(POLL_INTERVAL);
                continue;
            }
            Err(_) => {
                return Err(AppError::Network(
                    "the sign-in listener stopped working".into(),
                ));
            }
        };
        let Some(line) = read_request_line(&mut stream) else {
            continue;
        };
        match parse_callback(&line, &session.state) {
            Callback::Code(code) => {
                respond(&mut stream, "200 OK", PAGE_OK);
                return Ok(code);
            }
            Callback::Failed(error) => {
                respond(&mut stream, "200 OK", PAGE_ERROR);
                return Err(match error.as_str() {
                    "access_denied" => oauth::map_error_code("access_denied"),
                    other if other.chars().all(|c| c.is_ascii_lowercase() || c == '_') => {
                        oauth::map_error_code(other)
                    }
                    _ => oauth::map_error_code("unknown"),
                });
            }
            Callback::BadState => respond(&mut stream, "400 Bad Request", PAGE_ERROR),
            Callback::Other => respond(&mut stream, "404 Not Found", PAGE_ERROR),
        }
    }
}

// ----------------------------------------------------------------------- http

/// POST of a form body with optional HTTP Basic credentials, answered with JSON. As in
/// [`oauth::JsonPost`] the body is returned whatever the status is.
pub trait FormPost {
    fn post_form(
        &self,
        url: &str,
        basic: Option<(&str, &str)>,
        fields: &[(&str, &str)],
    ) -> AppResult<Value>;
}

/// The real network.
pub struct ReqwestForm;

impl FormPost for ReqwestForm {
    fn post_form(
        &self,
        url: &str,
        basic: Option<(&str, &str)>,
        fields: &[(&str, &str)],
    ) -> AppResult<Value> {
        let client = reqwest::blocking::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .user_agent(concat!("GitPurr/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| AppError::Network("could not start the HTTP client".into()))?;
        let mut req = client
            .post(url)
            .header("Accept", "application/json")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form_encode(fields));
        if let Some((user, password)) = basic {
            req = req.header("Authorization", basic_auth_header(user, password));
        }
        let resp = req.send().map_err(|e| {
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

fn credentials(cfg: &OAuthConfig) -> Option<(&str, &str)> {
    cfg.client_secret
        .as_deref()
        .map(|secret| (cfg.client_id.as_str(), secret))
}

/// Exchanges the authorization `code` (and the PKCE `verifier`) for tokens.
pub fn exchange_code(
    http: &dyn FormPost,
    cfg: &OAuthConfig,
    code: &str,
    verifier: &str,
    now: u64,
) -> AppResult<OAuthTokens> {
    let answer = http.post_form(
        &cfg.token_url,
        credentials(cfg),
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", verifier),
        ],
    )?;
    match oauth::parse_token_response(&answer, now)? {
        PollStep::Granted(tokens) => Ok(tokens),
        _ => Err(AppError::Network(
            "unexpected answer to the sign-in request".into(),
        )),
    }
}

/// Refreshes an OAuth `secret` at the token endpoint of `cfg`. A rotated refresh token replaces
/// the old one; a refused one means the user has to sign in again.
pub fn refresh_secret(
    http: &dyn FormPost,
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
    let answer = http.post_form(
        &cfg.token_url,
        credentials(cfg),
        &[("grant_type", "refresh_token"), ("refresh_token", old)],
    )?;
    oauth::apply_refresh(&answer, old, scopes, now)
}

/// Waits for the browser and trades the code for tokens.
pub fn complete(
    http: &dyn FormPost,
    cfg: &OAuthConfig,
    session: &AuthCodeSession,
    cancel: &AtomicBool,
    now: u64,
) -> AppResult<OAuthTokens> {
    let code = wait_for_callback(session, cancel, CALLBACK_TIMEOUT)?;
    exchange_code(http, cfg, &code, &session.verifier, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::integrations::oauth_config::OAuthFlow;
    use serde_json::json;
    use std::cell::RefCell;

    const SECRET: &str = "very-secret-client-secret";

    fn cfg() -> OAuthConfig {
        OAuthConfig {
            flow: OAuthFlow::AuthCode,
            client_id: "cid".into(),
            client_secret: Some(SECRET.into()),
            authorize_url: "https://example.test/authorize".into(),
            device_code_url: String::new(),
            token_url: "https://example.test/token".into(),
            scopes: String::new(),
            revoke_url: String::new(),
        }
    }

    type Call = (String, Option<(String, String)>, Vec<(String, String)>);

    /// Fake network: answers in order and records `(url, basic, fields)`.
    struct Fake {
        answers: RefCell<Vec<AppResult<Value>>>,
        calls: RefCell<Vec<Call>>,
    }

    impl Fake {
        fn new(answers: Vec<AppResult<Value>>) -> Self {
            Self {
                answers: RefCell::new(answers),
                calls: RefCell::new(Vec::new()),
            }
        }
    }

    impl FormPost for Fake {
        fn post_form(
            &self,
            url: &str,
            basic: Option<(&str, &str)>,
            fields: &[(&str, &str)],
        ) -> AppResult<Value> {
            self.calls.borrow_mut().push((
                url.to_string(),
                basic.map(|(u, p)| (u.to_string(), p.to_string())),
                fields
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            ));
            self.answers.borrow_mut().remove(0)
        }
    }

    fn oauth_secret() -> Secret {
        Secret::OAuth {
            access_token: "old-access".into(),
            refresh_token: Some("old-refresh".into()),
            expires_at: Some(1),
            scopes: vec!["repository".into()],
        }
    }

    fn get(port: u16, target: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn pkce_challenge_matches_the_rfc_example() {
        assert_eq!(
            code_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn authorize_url_carries_state_and_pkce() {
        let url = authorize_url(&cfg(), "st ate", "chal");
        assert!(url.starts_with("https://example.test/authorize?client_id=cid&response_type=code"));
        assert!(url.contains("&state=st%20ate"));
        assert!(url.contains("&code_challenge=chal&code_challenge_method=S256"));
        assert!(!url.contains("scope="));
        assert!(!url.contains(SECRET));
    }

    #[test]
    fn begin_generates_distinct_random_values() {
        let a = begin(&cfg(), 0).unwrap();
        let b = begin(&cfg(), 0).unwrap();
        assert_ne!(a.state, b.state);
        assert_ne!(a.verifier, b.verifier);
        assert!(a.state.len() >= 43);
        assert!(
            a.authorize_url
                .contains(&format!("state={}", percent_encode(&a.state)))
        );
        assert!(
            a.authorize_url
                .contains(&format!("code_challenge={}", code_challenge(&a.verifier)))
        );
        assert!(!a.authorize_url.contains(&a.verifier));
    }

    #[test]
    fn parses_callback_requests() {
        let ok = parse_callback("GET /callback?code=a%2Fb&state=S HTTP/1.1", "S");
        assert_eq!(ok, Callback::Code("a/b".into()));
        assert_eq!(
            parse_callback("GET /callback?error=access_denied&state=S HTTP/1.1", "S"),
            Callback::Failed("access_denied".into())
        );
        assert_eq!(
            parse_callback("GET /callback?code=a&state=EVIL HTTP/1.1", "S"),
            Callback::BadState
        );
        assert_eq!(
            parse_callback("GET /callback?code=a HTTP/1.1", "S"),
            Callback::BadState
        );
        assert_eq!(
            parse_callback("GET /callback?state=S HTTP/1.1", "S"),
            Callback::Failed("invalid_request".into())
        );
        assert_eq!(
            parse_callback("GET /favicon.ico HTTP/1.1", "S"),
            Callback::Other
        );
        assert_eq!(
            parse_callback("POST /callback?code=a&state=S HTTP/1.1", "S"),
            Callback::Other
        );
        assert_eq!(parse_callback("", "S"), Callback::Other);
    }

    #[test]
    fn percent_round_trip() {
        let raw = "a b/ü&=%";
        assert_eq!(percent_decode(&percent_encode(raw)), raw);
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
    }

    #[test]
    fn form_body_is_percent_encoded() {
        assert_eq!(
            form_encode(&[("grant_type", "authorization_code"), ("code", "a b&c")]),
            "grant_type=authorization_code&code=a%20b%26c"
        );
    }

    #[test]
    fn basic_header_encodes_id_and_secret() {
        assert_eq!(basic_auth_header("me", "pw"), "Basic bWU6cHc=");
    }

    #[test]
    fn listener_happy_path_ignores_noise_and_serves_the_page() {
        let session = begin(&cfg(), 0).unwrap();
        let port = session.port();
        let state = session.state.clone();
        let client = std::thread::spawn(move || {
            let fav = get(port, "/favicon.ico");
            let evil = get(port, "/callback?code=stolen&state=EVIL");
            let ok = get(port, &format!("/callback?code=the-code&state={state}"));
            (fav, evil, ok)
        });
        let code =
            wait_for_callback(&session, &AtomicBool::new(false), Duration::from_secs(10)).unwrap();
        assert_eq!(code, "the-code");
        let (fav, evil, ok) = client.join().unwrap();
        assert!(fav.starts_with("HTTP/1.1 404"));
        assert!(evil.starts_with("HTTP/1.1 400"));
        assert!(ok.starts_with("HTTP/1.1 200"));
        assert!(ok.contains("You can close this tab and return to GitPurr"));
        assert!(ok.contains("Ya puedes cerrar esta pesta"));
    }

    #[test]
    fn user_denial_is_reported() {
        let session = begin(&cfg(), 0).unwrap();
        let port = session.port();
        let state = session.state.clone();
        let client = std::thread::spawn(move || {
            get(
                port,
                &format!("/callback?error=access_denied&state={state}"),
            )
        });
        let err = wait_for_callback(&session, &AtomicBool::new(false), Duration::from_secs(10))
            .unwrap_err();
        assert!(matches!(err, AppError::OAuthDenied(_)));
        client.join().unwrap();
    }

    #[test]
    fn times_out_when_nobody_comes_back() {
        let session = begin(&cfg(), 0).unwrap();
        let err = wait_for_callback(
            &session,
            &AtomicBool::new(false),
            Duration::from_millis(120),
        )
        .unwrap_err();
        assert!(matches!(err, AppError::OAuthExpired(_)));
    }

    #[test]
    fn cancel_stops_the_wait() {
        let session = begin(&cfg(), 0).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            flag.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let err = wait_for_callback(&session, &cancel, Duration::from_secs(30)).unwrap_err();
        assert!(matches!(err, AppError::Cancelled(_)));
        assert!(started.elapsed() < Duration::from_secs(5));
        stopper.join().unwrap();
    }

    #[test]
    fn busy_port_gives_a_friendly_error() {
        let first = begin(&cfg(), 0).unwrap();
        let err = begin(&cfg(), first.port()).err().unwrap();
        assert_eq!(err.kind(), "oauthPortInUse");
        assert!(err.to_string().contains(&first.port().to_string()));
        assert!(err.to_string().contains("in use"));
    }

    #[test]
    fn exchange_sends_the_code_and_verifier_with_basic_credentials() {
        let http = Fake::new(vec![Ok(json!({
            "access_token": "a", "refresh_token": "r", "expires_in": 7200,
            "scopes": "account repository", "token_type": "bearer"
        }))]);
        let tokens = exchange_code(&http, &cfg(), "the-code", "the-verifier", 1000).unwrap();
        assert_eq!(tokens.access_token, "a");
        assert_eq!(tokens.refresh_token.as_deref(), Some("r"));
        assert_eq!(tokens.expires_at, Some(8200));
        assert_eq!(tokens.scopes, vec!["account", "repository"]);
        let calls = http.calls.borrow();
        assert_eq!(calls[0].0, "https://example.test/token");
        assert_eq!(calls[0].1, Some(("cid".to_string(), SECRET.to_string())));
        assert!(
            calls[0]
                .2
                .contains(&("grant_type".into(), "authorization_code".into()))
        );
        assert!(calls[0].2.contains(&("code".into(), "the-code".into())));
        assert!(
            calls[0]
                .2
                .contains(&("code_verifier".into(), "the-verifier".into()))
        );
    }

    #[test]
    fn exchange_errors_never_contain_the_secret() {
        for answer in [
            Ok(json!({ "error": "invalid_client", "error_description": SECRET })),
            Ok(json!({ "error": "invalid_grant" })),
            Ok(json!({ "error": SECRET })),
            Ok(json!({ "unexpected": true })),
            Err(AppError::Network("the sign-in request failed".into())),
        ] {
            let http = Fake::new(vec![answer]);
            let err = exchange_code(&http, &cfg(), "c", "v", 1).unwrap_err();
            assert!(!err.to_string().contains(SECRET), "{err}");
            assert!(!format!("{err:?}").contains(SECRET));
        }
    }

    #[test]
    fn refresh_stores_the_rotated_token_or_keeps_the_old_one() {
        let http = Fake::new(vec![
            Ok(json!({ "access_token": "new", "refresh_token": "rot", "expires_in": 7200 })),
            Ok(json!({ "access_token": "new2", "expires_in": 7200 })),
        ]);
        let first = refresh_secret(&http, &cfg(), &oauth_secret(), 100).unwrap();
        assert_eq!(
            first,
            Secret::OAuth {
                access_token: "new".into(),
                refresh_token: Some("rot".into()),
                expires_at: Some(7300),
                scopes: vec!["repository".into()],
            }
        );
        let second = refresh_secret(&http, &cfg(), &oauth_secret(), 100).unwrap();
        let Secret::OAuth { refresh_token, .. } = second else {
            panic!("not oauth")
        };
        assert_eq!(refresh_token.as_deref(), Some("old-refresh"));
        let calls = http.calls.borrow();
        assert!(
            calls[0]
                .2
                .contains(&("grant_type".into(), "refresh_token".into()))
        );
        assert!(
            calls[0]
                .2
                .contains(&("refresh_token".into(), "old-refresh".into()))
        );
        assert_eq!(calls[0].1.as_ref().unwrap().0, "cid");
    }

    #[test]
    fn refresh_with_a_refused_token_asks_to_sign_in_again() {
        let http = Fake::new(vec![Ok(json!({ "error": "invalid_grant" }))]);
        let err = refresh_secret(&http, &cfg(), &oauth_secret(), 1).unwrap_err();
        assert!(matches!(err, AppError::OAuthReauth(_)));
        let no_refresh = Secret::OAuth {
            access_token: "a".into(),
            refresh_token: None,
            expires_at: None,
            scopes: vec![],
        };
        let err = refresh_secret(&http, &cfg(), &no_refresh, 1).unwrap_err();
        assert!(matches!(err, AppError::OAuthReauth(_)));
    }

    #[test]
    fn complete_runs_the_whole_flow() {
        let session = begin(&cfg(), 0).unwrap();
        let port = session.port();
        let state = session.state.clone();
        let verifier = session.verifier.clone();
        let client =
            std::thread::spawn(move || get(port, &format!("/callback?code=xyz&state={state}")));
        let http = Fake::new(vec![Ok(json!({ "access_token": "a", "expires_in": 60 }))]);
        let tokens = complete(&http, &cfg(), &session, &AtomicBool::new(false), 10).unwrap();
        client.join().unwrap();
        assert_eq!(tokens.access_token, "a");
        let calls = http.calls.borrow();
        assert!(calls[0].2.contains(&("code".into(), "xyz".into())));
        assert!(calls[0].2.contains(&("code_verifier".into(), verifier)));
    }
}
