//! Local model servers: Ollama and LM Studio (OpenAI-compatible). Plain HTTP to the machine's
//! own loopback by default; no key is ever sent.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::error::{AppError, AppResult};

pub const OLLAMA_DEFAULT_URL: &str = "http://127.0.0.1:11434";
pub const LMSTUDIO_DEFAULT_URL: &str = "http://127.0.0.1:1234/v1";
/// Context window asked from Ollama (its default of 4096 tokens would cut a diff silently).
const OLLAMA_NUM_CTX: u32 = 16_384;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Server {
    Ollama,
    LmStudio,
}

/// `base` without trailing slashes, or `default` when it is empty.
pub fn normalize_base(base: Option<&str>, default: &str) -> String {
    let b = base.map(str::trim).unwrap_or("");
    if b.is_empty() {
        default.to_string()
    } else {
        b.trim_end_matches('/').to_string()
    }
}

fn client(timeout: Duration) -> AppResult<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(timeout)
        .build()
        .map_err(|e| AppError::Other(e.to_string()))
}

// --- JSON layer -----------------------------------------------------------------------------

pub fn models_url(server: Server, base: &str) -> String {
    match server {
        Server::Ollama => format!("{base}/api/tags"),
        Server::LmStudio => format!("{base}/models"),
    }
}

pub fn chat_url(server: Server, base: &str) -> String {
    match server {
        Server::Ollama => format!("{base}/api/chat"),
        Server::LmStudio => format!("{base}/chat/completions"),
    }
}

/// Model names from `/api/tags` (`{"models":[{"name":..}]}`) or `/v1/models`
/// (`{"data":[{"id":..}]}`).
pub fn parse_models(server: Server, json: &Value) -> Vec<String> {
    let (list, key) = match server {
        Server::Ollama => ("models", "name"),
        Server::LmStudio => ("data", "id"),
    };
    let mut names: Vec<String> = json
        .get(list)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|m| m.get(key).and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if server == Server::LmStudio {
        // Embedding models cannot chat.
        names.retain(|n| !n.to_ascii_lowercase().contains("embed"));
    }
    names
}

pub fn chat_body(server: Server, model: &str, prompt: &str) -> Value {
    match server {
        Server::Ollama => json!({
            "model": model,
            "messages": [{ "role": "user", "content": prompt }],
            "stream": false,
            "options": { "temperature": 0.2, "num_ctx": OLLAMA_NUM_CTX },
        }),
        Server::LmStudio => json!({
            "model": model,
            "messages": [{ "role": "user", "content": prompt }],
            "stream": false,
            "temperature": 0.2,
        }),
    }
}

/// The answer text of a chat response.
pub fn parse_chat(server: Server, json: &Value) -> Option<String> {
    let text = match server {
        Server::Ollama => json.pointer("/message/content"),
        Server::LmStudio => json.pointer("/choices/0/message/content"),
    }?;
    text.as_str().map(str::to_string)
}

/// The message of an error response (`{"error":"..."}` or `{"error":{"message":"..."}}`).
pub fn parse_error(json: &Value) -> Option<String> {
    let e = json.get("error")?;
    e.as_str()
        .or_else(|| e.get("message").and_then(Value::as_str))
        .map(str::to_string)
}

// --- HTTP -----------------------------------------------------------------------------------

fn unreachable_error(server: Server, base: &str) -> AppError {
    let name = match server {
        Server::Ollama => "Ollama",
        Server::LmStudio => "LM Studio",
    };
    AppError::AiUnavailable(format!("{name} is not running at {base}"))
}

/// Models offered by the server; `AiUnavailable` when it does not answer.
pub fn list_models(server: Server, base: &str, timeout: Duration) -> AppResult<Vec<String>> {
    let res = client(timeout)?
        .get(models_url(server, base))
        .send()
        .map_err(|_| unreachable_error(server, base))?;
    if !res.status().is_success() {
        return Err(AppError::Other(format!(
            "the server answered with HTTP {}",
            res.status().as_u16()
        )));
    }
    let json: Value = res
        .json()
        .map_err(|e| AppError::Other(format!("unexpected answer from the server: {e}")))?;
    Ok(parse_models(server, &json))
}

fn chat_blocking(
    server: Server,
    base: &str,
    model: &str,
    prompt: &str,
    timeout: Duration,
) -> AppResult<String> {
    let res = client(timeout)?
        .post(chat_url(server, base))
        .json(&chat_body(server, model, prompt))
        .send()
        .map_err(|e| {
            if e.is_timeout() {
                AppError::Timeout(format!(
                    "the model did not answer within {} seconds",
                    timeout.as_secs()
                ))
            } else {
                unreachable_error(server, base)
            }
        })?;
    let status = res.status();
    let json: Value = res.json().unwrap_or(Value::Null);
    if !status.is_success() {
        let detail = parse_error(&json).unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
        return Err(AppError::Other(detail));
    }
    parse_chat(server, &json).ok_or_else(|| AppError::AiEmpty("the model returned no text".into()))
}

/// Sends the prompt and waits for the answer, giving up on `cancel` or after `timeout`. The
/// request runs on its own thread so a cancel does not have to wait for the model.
pub fn chat(
    server: Server,
    base: &str,
    model: &str,
    prompt: &str,
    timeout: Duration,
    cancel: &AtomicBool,
) -> AppResult<String> {
    let (tx, rx) = mpsc::channel();
    let (base_o, model_o, prompt_o) = (base.to_string(), model.to_string(), prompt.to_string());
    std::thread::spawn(move || {
        let _ = tx.send(chat_blocking(server, &base_o, &model_o, &prompt_o, timeout));
    });
    let deadline = Instant::now() + timeout + Duration::from_secs(2);
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(AppError::Cancelled("cancelled".into()));
        }
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(result) => return result,
            Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() >= deadline => {
                return Err(AppError::Timeout(format!(
                    "the model did not answer within {} seconds",
                    timeout.as_secs()
                )));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(AppError::Other("the request stopped unexpectedly".into()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn normalizes_base_urls() {
        assert_eq!(normalize_base(None, OLLAMA_DEFAULT_URL), OLLAMA_DEFAULT_URL);
        assert_eq!(
            normalize_base(Some("  "), LMSTUDIO_DEFAULT_URL),
            LMSTUDIO_DEFAULT_URL
        );
        assert_eq!(
            normalize_base(Some("http://host:1/v1///"), "x"),
            "http://host:1/v1"
        );
    }

    #[test]
    fn builds_urls_and_bodies() {
        assert_eq!(
            models_url(Server::Ollama, "http://h:1"),
            "http://h:1/api/tags"
        );
        assert_eq!(
            models_url(Server::LmStudio, "http://h:1/v1"),
            "http://h:1/v1/models"
        );
        assert_eq!(
            chat_url(Server::Ollama, "http://h:1"),
            "http://h:1/api/chat"
        );
        assert_eq!(
            chat_url(Server::LmStudio, "http://h:1/v1"),
            "http://h:1/v1/chat/completions"
        );
        let o = chat_body(Server::Ollama, "qwen", "hi");
        assert_eq!(o["model"], "qwen");
        assert_eq!(o["stream"], false);
        assert_eq!(o["messages"][0]["content"], "hi");
        assert_eq!(o["options"]["num_ctx"], OLLAMA_NUM_CTX);
        let l = chat_body(Server::LmStudio, "m", "hi");
        assert_eq!(l["messages"][0]["role"], "user");
        assert_eq!(l["stream"], false);
    }

    #[test]
    fn parses_model_lists() {
        let o = json!({"models":[{"name":"qwen3:8b"},{"name":"llama3"}]});
        assert_eq!(parse_models(Server::Ollama, &o), ["qwen3:8b", "llama3"]);
        let l = json!({"data":[{"id":"a/b"},{"id":"text-embedding-nomic-embed"}]});
        assert_eq!(parse_models(Server::LmStudio, &l), ["a/b"]);
        assert!(parse_models(Server::Ollama, &json!({})).is_empty());
    }

    #[test]
    fn parses_chat_answers_and_errors() {
        let o = json!({"message":{"role":"assistant","content":"fix: a"}});
        assert_eq!(parse_chat(Server::Ollama, &o).as_deref(), Some("fix: a"));
        let l = json!({"choices":[{"message":{"content":"feat: b"}}]});
        assert_eq!(parse_chat(Server::LmStudio, &l).as_deref(), Some("feat: b"));
        assert_eq!(parse_chat(Server::Ollama, &json!({})), None);
        assert_eq!(
            parse_error(&json!({"error":"model not found"})).as_deref(),
            Some("model not found")
        );
        assert_eq!(
            parse_error(&json!({"error":{"message":"bad"}})).as_deref(),
            Some("bad")
        );
    }

    /// Serves one canned HTTP response per connection and records the request line and body.
    fn serve(responses: Vec<(u16, String)>) -> (String, mpsc::Receiver<(String, String)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for (status, body) in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let header_end = loop {
                    let n = stream.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        break buf.len();
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break p + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0);
                while buf.len() < header_end + len {
                    let n = stream.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let req_body = String::from_utf8_lossy(&buf[header_end..]).into_owned();
                let _ = tx.send((head.lines().next().unwrap_or("").to_string(), req_body));
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        (base, rx)
    }

    #[test]
    fn lists_models_over_http() {
        let (base, rx) = serve(vec![(200, r#"{"models":[{"name":"qwen3:8b"}]}"#.into())]);
        let models = list_models(Server::Ollama, &base, Duration::from_secs(5)).unwrap();
        assert_eq!(models, ["qwen3:8b"]);
        assert!(rx.recv().unwrap().0.starts_with("GET /api/tags"));
    }

    #[test]
    fn chats_with_ollama_and_lm_studio() {
        let (base, rx) = serve(vec![(
            200,
            r#"{"message":{"content":"fix: parse"}}"#.into(),
        )]);
        let cancel = AtomicBool::new(false);
        let out = chat(
            Server::Ollama,
            &base,
            "m",
            "the prompt",
            Duration::from_secs(5),
            &cancel,
        )
        .unwrap();
        assert_eq!(out, "fix: parse");
        let (line, body) = rx.recv().unwrap();
        assert!(line.starts_with("POST /api/chat"));
        assert!(body.contains("the prompt"));

        let (base, rx) = serve(vec![(
            200,
            r#"{"choices":[{"message":{"content":"feat: x"}}]}"#.into(),
        )]);
        let base = format!("{base}/v1");
        let out = chat(
            Server::LmStudio,
            &base,
            "m",
            "p",
            Duration::from_secs(5),
            &cancel,
        )
        .unwrap();
        assert_eq!(out, "feat: x");
        assert!(
            rx.recv()
                .unwrap()
                .0
                .starts_with("POST /v1/chat/completions")
        );
    }

    #[test]
    fn server_errors_become_readable() {
        let (base, _rx) = serve(vec![(404, r#"{"error":"model 'zzz' not found"}"#.into())]);
        let cancel = AtomicBool::new(false);
        let err = chat(
            Server::Ollama,
            &base,
            "zzz",
            "p",
            Duration::from_secs(5),
            &cancel,
        )
        .unwrap_err();
        assert!(
            matches!(&err, AppError::Other(m) if m.contains("not found")),
            "{err:?}"
        );
    }

    #[test]
    fn a_closed_port_means_not_running() {
        let port = {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let base = format!("http://127.0.0.1:{port}");
        let err = list_models(Server::Ollama, &base, Duration::from_secs(2)).unwrap_err();
        assert!(matches!(err, AppError::AiUnavailable(_)), "{err:?}");
    }

    #[test]
    fn cancel_does_not_wait_for_the_model() {
        // Accepts the connection and never answers.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let conn = listener.accept();
            std::thread::sleep(Duration::from_secs(5));
            drop(conn);
        });
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            flag.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let err = chat(
            Server::Ollama,
            &base,
            "m",
            "p",
            Duration::from_secs(30),
            &cancel,
        )
        .unwrap_err();
        assert!(matches!(err, AppError::Cancelled(_)), "{err:?}");
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
