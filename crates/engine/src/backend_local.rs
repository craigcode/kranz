//! Local OpenAI-compatible HTTP backend (`f-2-1`): the first `AgentBackend`
//! that drives an in-engine `reqwest` client rather than a spawned CLI
//! subprocess. Talks to `{base_url}/v1/chat/completions` in non-streaming
//! mode.
//!
//! Single-shot only, mirroring `backend_kimi`: [`LocalSession::send_user_message`]
//! always errors and a `resume`d [`SessionSpec`] is rejected at the seam.
//! Unlike every other backend, the entire request/response round trip
//! happens synchronously inside [`LocalBackend::start`] (there is no child
//! process stdout to poll), so the resulting [`LocalSession`] is just a
//! pre-computed queue of events plus a final [`SessionExit`].
//!
//! Because this HTTP call runs inside the engine process rather than the
//! sandboxed worker subprocess, it needs no localhost egress-allowlist
//! entry.

use crate::backend::{
    AgentBackend, AgentEvent, AgentSession, PromptMode, SessionExit, SessionSpec,
};
use crate::error::{EngineError, Result};
use crate::stream_bounds::TailWindow;
use crate::types::TokenUsage;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::time::Duration;

/// Max characters of a response/error body included in failure messages.
const BODY_TAIL_CHARS: usize = 500;

/// One chat-completions round trip never blocks a mission longer than this.
/// Ten minutes mirrors the contract-command cap
/// (`command_exec::COMMAND_TIMEOUT`): local inference of a large prompt
/// legitimately takes minutes, but a hung or malicious endpoint must fail
/// the session, never stall the mission forever.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(600);

/// Max bytes retained from a response body. Real chat completions are
/// KiB-scale; past this cap the body is tailed with a truncation marker (a
/// success body that large then fails JSON parsing honestly) instead of
/// exhausting host memory on an unbounded response.
const RESPONSE_BODY_CAP: usize = 8 * 1024 * 1024;

/// Deliberately crude token estimate (docs/scoping don't yet have a
/// tokenizer dependency for arbitrary local models): 4 chars/token over the
/// assembled message contents. Only used to enforce `context_budget` before
/// spending an HTTP round trip; never used for cost accounting (cost is
/// always `$0.0` for a local run).
const CHARS_PER_TOKEN: usize = 4;

/// Last `max` characters of `text`.
fn last_chars(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let start = chars.len().saturating_sub(max);
    chars[start..].iter().collect()
}

fn prompt_text(spec: &SessionSpec) -> &str {
    match &spec.prompt {
        PromptMode::SingleShot(text) => text.as_str(),
        PromptMode::Streaming(text) => text.as_str(),
    }
}

/// Assemble the OpenAI-style `messages` array: an optional system message
/// from `append_system_prompt` (when non-empty) followed by the user prompt.
fn build_messages(spec: &SessionSpec) -> Vec<Value> {
    let mut messages = Vec::new();
    if let Some(system) = &spec.append_system_prompt {
        if !system.is_empty() {
            messages.push(json!({"role": "system", "content": system}));
        }
    }
    messages.push(json!({"role": "user", "content": prompt_text(spec)}));
    messages
}

/// `chars/4`, rounded up, summed over every message's `content`.
fn estimate_tokens(messages: &[Value]) -> u32 {
    let total_chars: usize = messages
        .iter()
        .filter_map(|m| m.get("content").and_then(Value::as_str))
        .map(|s| s.chars().count())
        .sum();
    total_chars.div_ceil(CHARS_PER_TOKEN) as u32
}

/// Pull the assistant message text and token usage out of an OpenAI-shaped
/// chat-completions response body.
fn extract_completion(body: &Value) -> std::result::Result<(String, TokenUsage), String> {
    let content = body
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            format!(
                "response missing choices[0].message.content; body tail: {}",
                last_chars(&body.to_string(), BODY_TAIL_CHARS)
            )
        })?
        .to_string();
    let usage = body.get("usage");
    let input = usage
        .and_then(|u| u.get("prompt_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output = usage
        .and_then(|u| u.get("completion_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Ok((
        content,
        TokenUsage {
            input,
            output,
            cache_read: 0,
            cache_write: 0,
        },
    ))
}

/// Read a response body retaining only the bounded tail (chunked via
/// `Response::chunk` — the core reqwest API, no `stream` feature needed): a
/// malicious endpoint streaming an unbounded body cannot exhaust host
/// memory. A read error is returned beside whatever was already received,
/// so a body cut short reports the transport failure and not a parse error.
async fn read_body_tail(
    mut response: reqwest::Response,
    cap: usize,
) -> (String, Option<reqwest::Error>) {
    let mut window = TailWindow::new(cap);
    let error = loop {
        match response.chunk().await {
            Ok(Some(chunk)) => window.push(&chunk),
            Ok(None) => break None,
            Err(e) => break Some(e),
        }
    };
    (window.render(), error)
}

// ---------------------------------------------------------------------------
// Backend
// ---------------------------------------------------------------------------

/// The [`AgentBackend`] for an OpenAI-compatible `/v1/chat/completions`
/// endpoint, constructed from a role's `base_url`/`temperature`/
/// `contextBudget` config fields.
#[derive(Debug, Clone)]
pub struct LocalBackend {
    base_url: String,
    temperature: Option<f64>,
    context_budget: u32,
    request_timeout: Duration,
    body_cap: usize,
    /// `None` when the restricted client could not be built. A default
    /// client would follow redirects and honour proxy variables, so the
    /// session fails instead.
    client: Option<reqwest::Client>,
}

impl LocalBackend {
    pub fn new(base_url: String, temperature: Option<f64>, context_budget: u32) -> Self {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .ok();
        LocalBackend {
            base_url,
            temperature,
            context_budget,
            request_timeout: REQUEST_TIMEOUT,
            body_cap: RESPONSE_BODY_CAP,
            client,
        }
    }
}

#[async_trait::async_trait]
impl AgentBackend for LocalBackend {
    async fn start(&self, spec: SessionSpec) -> Result<Box<dyn AgentSession>> {
        if spec.resume.is_some() {
            return Err(EngineError::Backend(
                "local backend is single-shot only; resume is unsupported".to_string(),
            ));
        }

        let Some(client) = self.client.clone() else {
            return Err(EngineError::Backend(
                "local backend could not build its HTTP client".to_string(),
            ));
        };
        let session_id = spec.session_id.clone();
        let model = spec.model.clone();
        let messages = build_messages(&spec);

        let estimated_tokens = estimate_tokens(&messages);
        if estimated_tokens > self.context_budget {
            return Ok(Box::new(LocalSession::context_budget_exceeded(
                session_id,
                model,
                estimated_tokens,
                self.context_budget,
            )));
        }

        let mut request_body = json!({
            "model": model,
            "messages": messages,
        });
        if let Some(temperature) = self.temperature {
            request_body["temperature"] = json!(temperature);
        }

        let url = format!(
            "{}/v1/chat/completions",
            self.base_url.trim_end_matches('/')
        );
        // The round trip runs inside the session, so the runner's cancel
        // select can drop it. Awaiting it here made a pause wait out the
        // whole request timeout.
        let (request_timeout, body_cap) = (self.request_timeout, self.body_cap);
        let request = async move {
            match client
                .post(&url)
                .json(&request_body)
                .timeout(request_timeout)
                .send()
                .await
            {
                Ok(response) => {
                    let status = response.status();
                    let (body_text, read_error) = read_body_tail(response, body_cap).await;
                    if let Some(e) = read_error {
                        Err(format!(
                            "local backend response body read failed: {e}; body tail: {}",
                            last_chars(&body_text, BODY_TAIL_CHARS)
                        ))
                    } else if status.is_success() {
                        match serde_json::from_str::<Value>(&body_text) {
                            Ok(parsed) => Ok(parsed),
                            Err(e) => Err(format!(
                                "failed to parse local backend response as JSON: {e}; body tail: {}",
                                last_chars(&body_text, BODY_TAIL_CHARS)
                            )),
                        }
                    } else {
                        Err(format!(
                            "local backend request failed with HTTP {status}; body tail: {}",
                            last_chars(&body_text, BODY_TAIL_CHARS)
                        ))
                    }
                }
                Err(e) if e.is_timeout() => Err(format!(
                    "local backend request timed out after {:?}",
                    request_timeout
                )),
                Err(e) => Err(format!("local backend request failed: {e}")),
            }
        };
        Ok(Box::new(LocalSession::pending(
            session_id,
            model,
            Box::pin(request),
        )))
    }
}

// ---------------------------------------------------------------------------
// Session
// ---------------------------------------------------------------------------

type Request =
    std::pin::Pin<Box<dyn std::future::Future<Output = std::result::Result<Value, String>> + Send>>;

/// A "session" over a single HTTP round trip. The first `next_event`
/// drives the request to completion and turns its outcome into an event
/// queue plus a terminal [`SessionExit`]; `abort` drops a request still in
/// flight.
pub struct LocalSession {
    session_id: String,
    model: String,
    request: Option<Request>,
    queue: VecDeque<AgentEvent>,
    pending_exit: Option<SessionExit>,
    exit: Option<SessionExit>,
}

impl LocalSession {
    fn pending(session_id: String, model: String, request: Request) -> Self {
        LocalSession {
            session_id,
            model,
            request: Some(request),
            queue: VecDeque::new(),
            pending_exit: None,
            exit: None,
        }
    }

    /// Build the event queue from the outcome of the HTTP round trip: `Ok`
    /// carries the parsed JSON body of a 2xx response, `Err` carries a
    /// descriptive failure message (transport error, non-2xx status, or an
    /// unparseable body).
    fn from_response(
        session_id: String,
        model: String,
        outcome: std::result::Result<Value, String>,
    ) -> Self {
        match outcome {
            Ok(body) => match extract_completion(&body) {
                Ok((content, usage)) => {
                    let mut queue = VecDeque::new();
                    queue.push_back(AgentEvent::Init {
                        session_id: session_id.clone(),
                        model,
                        raw: body.clone(),
                    });
                    queue.push_back(AgentEvent::Text {
                        text: content.clone(),
                        raw: body.clone(),
                    });
                    queue.push_back(AgentEvent::Result {
                        text: content,
                        is_error: false,
                        usage,
                        cost_usd: Some(0.0),
                        num_turns: Some(1),
                        raw: body,
                    });
                    LocalSession {
                        session_id,
                        model: String::new(),
                        request: None,
                        queue,
                        pending_exit: Some(SessionExit::Completed),
                        exit: None,
                    }
                }
                Err(message) => LocalSession {
                    session_id,
                    model: String::new(),
                    request: None,
                    queue: VecDeque::new(),
                    pending_exit: Some(SessionExit::Failed(message)),
                    exit: None,
                },
            },
            Err(message) => LocalSession {
                session_id,
                model: String::new(),
                request: None,
                queue: VecDeque::new(),
                pending_exit: Some(SessionExit::Failed(message)),
                exit: None,
            },
        }
    }

    /// The context-budget-exceeded path: no HTTP request is ever sent. A
    /// synthesized `Init` is still emitted (mirrors every other backend
    /// always producing one) before the session ends `Failed`.
    fn context_budget_exceeded(
        session_id: String,
        model: String,
        estimated_tokens: u32,
        context_budget: u32,
    ) -> Self {
        let mut queue = VecDeque::new();
        queue.push_back(AgentEvent::Init {
            session_id: session_id.clone(),
            model,
            raw: json!({}),
        });
        LocalSession {
            session_id,
            model: String::new(),
            request: None,
            queue,
            pending_exit: Some(SessionExit::Failed(format!(
                "prompt estimated at {estimated_tokens} tokens exceeds context budget of \
                 {context_budget} tokens; no request was sent"
            ))),
            exit: None,
        }
    }
}

#[async_trait::async_trait]
impl AgentSession for LocalSession {
    fn session_id(&self) -> String {
        self.session_id.clone()
    }

    async fn next_event(&mut self) -> Result<Option<AgentEvent>> {
        // Cancel-safe: a dropped call leaves the request in place for the
        // next call, or for `abort` to drop.
        if let Some(request) = self.request.as_mut() {
            let outcome = request.await;
            self.request = None;
            let settled = LocalSession::from_response(
                self.session_id.clone(),
                std::mem::take(&mut self.model),
                outcome,
            );
            self.queue = settled.queue;
            self.pending_exit = settled.pending_exit;
        }
        if let Some(event) = self.queue.pop_front() {
            return Ok(Some(event));
        }
        if self.exit.is_none() {
            self.exit = self.pending_exit.take();
        }
        Ok(None)
    }

    async fn send_user_message(&mut self, _text: &str) -> Result<()> {
        Err(EngineError::Backend(
            "local backend is single-shot only; send_user_message is unsupported".to_string(),
        ))
    }

    async fn abort(&mut self) -> Result<()> {
        self.request = None;
        self.queue.clear();
        if self.exit.is_none() {
            self.exit = Some(SessionExit::Aborted);
        }
        self.pending_exit = None;
        Ok(())
    }

    fn exit_status(&self) -> Option<SessionExit> {
        self.exit.clone()
    }
}

#[cfg(test)]
// pub(crate) so the orchestrator's confirm-on-pass tests (KRZ-206b) can drive
// a real LocalBackend against `spawn_stub` — the local functional validator's
// verdict then travels the same HTTP seam it does in production.
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::net::SocketAddr;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    const TEST_MODEL: &str = "local-test-model";

    fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack
            .windows(needle.len())
            .position(|window| window == needle)
    }

    /// Read one HTTP/1.1 request off `socket`: headers plus (if present) a
    /// `Content-Length`-sized body. Good enough for the small JSON requests
    /// this backend sends.
    async fn read_http_request(socket: &mut TcpStream) -> Vec<u8> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let header_end = find_subslice(&buf, b"\r\n\r\n");
            if let Some(header_end) = header_end {
                let headers = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let content_length: usize = headers
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        if name.eq_ignore_ascii_case("content-length") {
                            value.trim().parse().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                let body_start = header_end + 4;
                if buf.len() >= body_start + content_length {
                    break;
                }
            }
            match socket.read(&mut chunk).await {
                Ok(0) => break,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(_) => break,
            }
        }
        buf
    }

    /// Spawn an in-process stub `/v1/chat/completions` server that always
    /// replies with `status_line`/`body`, and hands back its base URL, a
    /// counter of requests actually received (so the context-budget test can
    /// assert zero HTTP traffic), and the raw bytes of the last request
    /// received (so the roundtrip test can assert on wire-level request
    /// correctness rather than just on the parsed response).
    /// pub(crate): the orchestrator's confirm-on-pass tests (KRZ-206b) drive
    /// a real [`LocalBackend`] against this stub.
    pub(crate) async fn spawn_stub(
        status_line: &'static str,
        body: String,
    ) -> (String, Arc<AtomicUsize>, Arc<Mutex<Vec<u8>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind stub");
        let addr: SocketAddr = listener.local_addr().expect("stub addr");
        let count = Arc::new(AtomicUsize::new(0));
        let count_for_task = Arc::clone(&count);
        let received = Arc::new(Mutex::new(Vec::new()));
        let received_for_task = Arc::clone(&received);
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = match listener.accept().await {
                    Ok(v) => v,
                    Err(_) => break,
                };
                count_for_task.fetch_add(1, Ordering::SeqCst);
                let request_bytes = read_http_request(&mut socket).await;
                *received_for_task.lock().expect("stub request lock") = request_bytes;
                let response = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        (format!("http://{addr}"), count, received)
    }

    fn base_spec(session_id: &str, prompt: &str, context_budget_prompt: bool) -> SessionSpec {
        let _ = context_budget_prompt;
        SessionSpec {
            cwd: PathBuf::from("."),
            prompt: PromptMode::SingleShot(prompt.to_string()),
            append_system_prompt: Some("be terse".to_string()),
            model: TEST_MODEL.to_string(),
            effort: String::new(),
            session_id: session_id.to_string(),
            resume: None,
            permission_mode: None,
            allowed_tools: vec![],
            disallowed_tools: vec![],
            tools: vec![],
            writable: true,
            settings_json: None,
            json_schema: None,
            max_budget_usd: None,
            max_turns: None,
            env: HashMap::new(),
            sandbox: None,
            hook_status: None,
        }
    }

    async fn drain(session: &mut dyn AgentSession) -> Vec<AgentEvent> {
        let mut events = Vec::new();
        while let Some(event) = session.next_event().await.expect("next_event") {
            events.push(event);
        }
        events
    }

    #[tokio::test]
    async fn local_http_roundtrip_yields_init_text_result_with_usage_and_zero_cost() {
        let stub_body = json!({
            "id": "chatcmpl-1",
            "choices": [{"message": {"role": "assistant", "content": "hello from stub"}}],
            "usage": {"prompt_tokens": 12, "completion_tokens": 34, "total_tokens": 46}
        })
        .to_string();
        let (base_url, requests, received) = spawn_stub("HTTP/1.1 200 OK", stub_body).await;

        let backend = LocalBackend::new(base_url, Some(0.2), 100_000);
        let spec = base_spec("sess-1", "do the thing", false);
        let mut session = backend.start(spec).await.expect("start");

        let events = drain(session.as_mut()).await;
        assert_eq!(requests.load(Ordering::SeqCst), 1);

        let raw_request = received.lock().expect("stub request lock").clone();
        let request_text = String::from_utf8_lossy(&raw_request).to_string();
        let request_line = request_text.lines().next().expect("request line");
        assert!(
            request_line.starts_with("POST "),
            "expected a POST request, got: {request_line}"
        );
        assert!(
            request_line
                .split_whitespace()
                .nth(1)
                .expect("request target")
                .ends_with("/v1/chat/completions"),
            "expected the request target to end with /v1/chat/completions, got: {request_line}"
        );
        let header_end = find_subslice(&raw_request, b"\r\n\r\n").expect("request headers");
        let request_body: Value = serde_json::from_slice(&raw_request[header_end + 4..])
            .expect("request body should be JSON");
        assert_eq!(request_body["model"], json!(TEST_MODEL));
        assert_eq!(request_body["temperature"], json!(0.2));
        let messages = request_body["messages"].as_array().expect("messages array");
        assert!(
            messages
                .iter()
                .any(|m| m["role"] == "system" && m["content"] == "be terse"),
            "expected the system message from append_system_prompt, got: {messages:?}"
        );
        assert_eq!(
            messages.last().expect("at least one message"),
            &json!({"role": "user", "content": "do the thing"})
        );

        assert!(
            matches!(&events[0], AgentEvent::Init { session_id, model, .. }
                if session_id == "sess-1" && model == TEST_MODEL)
        );
        assert!(matches!(&events[1], AgentEvent::Text { text, .. } if text == "hello from stub"));
        match &events[2] {
            AgentEvent::Result {
                text,
                is_error,
                usage,
                cost_usd,
                num_turns,
                ..
            } => {
                assert_eq!(text, "hello from stub");
                assert!(!is_error);
                assert_eq!(usage.input, 12);
                assert_eq!(usage.output, 34);
                assert_eq!(*cost_usd, Some(0.0));
                assert_eq!(*num_turns, Some(1));
            }
            other => panic!("expected terminal Result, got {other:?}"),
        }
        assert_eq!(events.len(), 3);
        assert_eq!(session.exit_status(), Some(SessionExit::Completed));
    }

    #[tokio::test]
    async fn local_http_rejects_resumed_spec() {
        let backend = LocalBackend::new("http://127.0.0.1:1".to_string(), None, 100_000);
        let mut spec = base_spec("sess-1", "do the thing", false);
        spec.resume = Some("sess-0".to_string());

        let result = backend.start(spec).await;
        assert!(result.is_err(), "expected resume to be rejected");
    }

    #[tokio::test]
    async fn local_http_send_user_message_errors() {
        let stub_body = json!({
            "choices": [{"message": {"role": "assistant", "content": "hi"}}],
            "usage": {"prompt_tokens": 1, "completion_tokens": 1}
        })
        .to_string();
        let (base_url, _requests, _received) = spawn_stub("HTTP/1.1 200 OK", stub_body).await;

        let backend = LocalBackend::new(base_url, None, 100_000);
        let spec = base_spec("sess-1", "do the thing", false);
        let mut session = backend.start(spec).await.expect("start");

        let result = session.send_user_message("nope").await;
        assert!(result.is_err(), "expected send_user_message to be rejected");
    }

    #[tokio::test]
    async fn local_http_500_fails_cleanly() {
        let (base_url, requests, _received) =
            spawn_stub("HTTP/1.1 500 Internal Server Error", "boom".to_string()).await;

        let backend = LocalBackend::new(base_url, None, 100_000);
        let spec = base_spec("sess-1", "do the thing", false);
        let mut session = backend.start(spec).await.expect("start");

        let events = drain(session.as_mut()).await;
        assert!(events.is_empty(), "expected no events on a failed response");
        assert_eq!(requests.load(Ordering::SeqCst), 1);

        match session.exit_status() {
            Some(SessionExit::Failed(message)) => {
                assert!(
                    message.contains("500"),
                    "expected the failure message to include the HTTP status, got: {message}"
                );
            }
            other => panic!("expected SessionExit::Failed, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn local_http_context_budget_exceeds_fails_cleanly() {
        let (base_url, requests, _received) = spawn_stub("HTTP/1.1 200 OK", "{}".to_string()).await;

        // context_budget of 1 token; any real prompt blows past it.
        let backend = LocalBackend::new(base_url, None, 1);
        let spec = base_spec(
            "sess-1",
            "this prompt is far too long for a one-token budget",
            false,
        );
        let mut session = backend.start(spec).await.expect("start");

        let events = drain(session.as_mut()).await;
        assert_eq!(
            requests.load(Ordering::SeqCst),
            0,
            "must not send an HTTP request when the context budget is exceeded"
        );
        assert_eq!(events.len(), 1, "expected only a synthesized Init event");
        assert!(matches!(&events[0], AgentEvent::Init { .. }));

        match session.exit_status() {
            Some(SessionExit::Failed(message)) => {
                assert!(
                    message.contains("context budget"),
                    "expected the failure message to name the context budget, got: {message}"
                );
            }
            other => panic!("expected SessionExit::Failed, got {other:?}"),
        }
    }

    /// Spawn an in-process stub that accepts connections and then holds them
    /// open WITHOUT ever responding (a hung endpoint). The held sockets keep
    /// the connections alive; the accept loop is dropped with the test
    /// runtime.
    async fn spawn_hung_stub() -> String {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind hung stub");
        let addr: SocketAddr = listener.local_addr().expect("hung stub addr");
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((socket, _)) = listener.accept().await {
                held.push(socket);
            }
        });
        format!("http://{addr}")
    }

    /// A pause must not wait out the request timeout: `start` returns
    /// before the endpoint answers and `abort` drops the request
    /// (2026-12-31 audit M10).
    #[tokio::test]
    async fn local_http_request_in_flight_can_be_aborted() {
        let base_url = spawn_hung_stub().await;
        let backend = LocalBackend::new(base_url, None, 100_000);
        let spec = base_spec("sess-abort", "do the thing", false);
        let mut session = tokio::time::timeout(Duration::from_secs(5), backend.start(spec))
            .await
            .expect("start must not wait for the endpoint")
            .expect("start");
        // The runner's cancel select drops an unfinished `next_event`.
        assert!(
            tokio::time::timeout(Duration::from_millis(100), session.next_event())
                .await
                .is_err()
        );
        session.abort().await.expect("abort");
        assert!(session.next_event().await.expect("next_event").is_none());
        assert_eq!(session.exit_status(), Some(SessionExit::Aborted));
    }

    /// A body cut short is a transport failure, named as one (2026-12-31
    /// audit M10).
    #[tokio::test]
    async fn local_http_truncated_body_reports_the_read_failure() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let _ = read_http_request(&mut socket).await;
                let _ = socket
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{\"cho")
                    .await;
                let _ = socket.shutdown().await;
            }
        });
        let backend = LocalBackend::new(format!("http://{addr}"), None, 100_000);
        let mut session = backend
            .start(base_spec("sess-cut", "do the thing", false))
            .await
            .expect("start");
        drain(session.as_mut()).await;
        match session.exit_status() {
            Some(SessionExit::Failed(message)) => {
                assert!(message.contains("body read failed"), "{message}")
            }
            other => panic!("expected SessionExit::Failed, got {other:?}"),
        }
    }

    /// A hung endpoint must fail the session at the request timeout, not
    /// stall the mission forever (hostile-workload finding: the local
    /// backend previously had no timeout at all).
    #[tokio::test]
    async fn local_http_hung_endpoint_times_out_instead_of_stalling() {
        let base_url = spawn_hung_stub().await;
        let mut backend = LocalBackend::new(base_url, None, 100_000);
        backend.request_timeout = Duration::from_millis(200);

        let start = std::time::Instant::now();
        let spec = base_spec("sess-hung", "do the thing", false);
        let mut session = backend.start(spec).await.expect("start");
        let events = drain(session.as_mut()).await;

        assert!(events.is_empty(), "a timed-out request yields no events");
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the request returned near the 200ms timeout, not after a stall"
        );
        match session.exit_status() {
            Some(SessionExit::Failed(message)) => {
                assert!(
                    message.contains("timed out"),
                    "expected the failure to name the timeout, got: {message}"
                );
            }
            other => panic!("expected SessionExit::Failed, got {other:?}"),
        }
    }

    /// A response body over the cap is tailed with a marker: the failure
    /// message shows the END of the body and the marker, and stays bounded.
    #[tokio::test]
    async fn local_http_error_body_over_the_cap_is_tailed_with_a_marker() {
        let body = format!("{}{}", "x".repeat(4096), "BODY-END");
        let (base_url, _requests, _received) =
            spawn_stub("HTTP/1.1 500 Internal Server Error", body).await;
        let mut backend = LocalBackend::new(base_url, None, 100_000);
        backend.body_cap = 128;

        let spec = base_spec("sess-cap", "do the thing", false);
        let mut session = backend.start(spec).await.expect("start");
        let events = drain(session.as_mut()).await;
        assert!(events.is_empty(), "expected no events on a failed response");

        match session.exit_status() {
            Some(SessionExit::Failed(message)) => {
                assert!(
                    message.contains(crate::stream_bounds::TRUNCATION_MARKER),
                    "expected the truncation marker, got: {message}"
                );
                assert!(
                    message.contains("BODY-END"),
                    "expected the END of the body to be kept, got: {message}"
                );
                assert!(
                    message.len() < 1024,
                    "the surfaced body stayed bounded, got {} bytes",
                    message.len()
                );
            }
            other => panic!("expected SessionExit::Failed, got {other:?}"),
        }
    }

    /// A syntactically valid completion padded past the cap: the retained
    /// tail can no longer parse, so the session fails HONESTLY (with the
    /// marker) instead of retaining the whole body in memory.
    #[tokio::test]
    async fn local_http_success_body_over_the_cap_fails_honestly_with_a_marker() {
        let body = format!(
            "{}{}",
            json!({"choices": [{"message": {"role": "assistant", "content": "hi"}}],
                   "usage": {"prompt_tokens": 1, "completion_tokens": 1}}),
            " ".repeat(4096)
        );
        let (base_url, _requests, _received) = spawn_stub("HTTP/1.1 200 OK", body).await;
        let mut backend = LocalBackend::new(base_url, None, 100_000);
        backend.body_cap = 128;

        let spec = base_spec("sess-cap200", "do the thing", false);
        let mut session = backend.start(spec).await.expect("start");
        let events = drain(session.as_mut()).await;
        assert!(
            events.is_empty(),
            "an unparseable over-cap body yields no events"
        );

        match session.exit_status() {
            Some(SessionExit::Failed(message)) => {
                assert!(
                    message.contains("failed to parse"),
                    "expected an honest parse failure, got: {message}"
                );
                assert!(
                    message.contains(crate::stream_bounds::TRUNCATION_MARKER),
                    "expected the truncation marker, got: {message}"
                );
            }
            other => panic!("expected SessionExit::Failed, got {other:?}"),
        }
    }
}
