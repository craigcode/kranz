//! `GET /api/tickets` and `GET /api/tickets/:slug` (roadmap f-3-1) driven
//! over the read-only convenience router (`kranz_server::router`), against a plain
//! tempdir repo with hand-written ticket `.md` + `.status` fixtures — no
//! git, no engine, no mock backend needed since these are pure reads.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use kranz_engine::ticket::Ticket;
use kranz_engine::timestamp::Timestamp;
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;
use std::sync::Once;
use tempfile::TempDir;
use tower::ServiceExt;

static ENV_ISOLATION: Once = Once::new();

/// Same git-isolation discipline as `tickets_host.rs`: a fresh repo per test,
/// masked global/system git config and `$HOME` so `MissionEngine::create`
/// never touches the developer's real git identity.
fn isolate_git_env() {
    ENV_ISOLATION.call_once(|| {
        let missing = std::env::temp_dir().join(format!(
            "kranz-tickets-rest-test-no-config-{}",
            std::process::id()
        ));
        std::env::set_var("GIT_CONFIG_GLOBAL", &missing);
        std::env::set_var("GIT_CONFIG_SYSTEM", &missing);
        if let Ok(ceiling) = std::fs::canonicalize(std::env::temp_dir()) {
            std::env::set_var("GIT_CEILING_DIRECTORIES", ceiling);
        }
        let home = std::env::temp_dir().join(format!(
            "kranz-tickets-rest-test-home-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&home);
        kranz_engine::test_dirs::remove_dir_at_exit(&home);
        std::env::set_var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, &home);
    });
}

fn git_available() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn raw_git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("spawn git");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Throwaway git repo with one commit; `None` (skip) when git is missing.
fn init_git_repo() -> Option<TempDir> {
    isolate_git_env();
    if !git_available() {
        kranz_engine::test_capability::skip(
            kranz_engine::test_capability::capability::GIT,
            "git is not on PATH",
        );
        return None;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let init = Command::new("git")
        .args(["init", "-b", "main"])
        .current_dir(dir.path())
        .output()
        .expect("spawn git init");
    if !init.status.success() {
        raw_git(dir.path(), &["init"]);
        raw_git(dir.path(), &["symbolic-ref", "HEAD", "refs/heads/main"]);
    }
    raw_git(dir.path(), &["config", "user.name", "test"]);
    raw_git(dir.path(), &["config", "user.email", "test@example.com"]);
    std::fs::write(dir.path().join("README.md"), "seed\n").unwrap();
    raw_git(dir.path(), &["add", "-A"]);
    raw_git(dir.path(), &["commit", "-m", "seed"]);
    Some(dir)
}

fn write_ticket(repo: &Path, slug: &str, body: &str) {
    let dir = Ticket::tickets_dir(repo);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{slug}.md")), body).unwrap();
}

fn write_status(repo: &Path, slug: &str, state: &str) {
    let dir = Ticket::tickets_dir(repo);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{slug}.status")),
        format!(r#"{{"state":"{state}"}}"#),
    )
    .unwrap();
}

const RATE_LIMIT_BODY: &str = "\
---
title: Rate limit
priority: 1
blocked-by: [auth]
---

## Goal
Add rate limiting.
";

const AUTH_BODY: &str = "\
---
title: Auth overhaul
priority: 2
---

## Goal
Rework auth.

## Needs context (from orchestrator)
- Which providers must stay supported?
- Should sessions survive the migration?
";

async fn body_json(response: axum::response::Response) -> Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn list_tickets_returns_summary_rows() {
    let tmp = TempDir::new().unwrap();
    write_ticket(tmp.path(), "rate-limit", RATE_LIMIT_BODY);
    write_status(tmp.path(), "rate-limit", "review");
    write_ticket(tmp.path(), "auth", AUTH_BODY);

    let app = kranz_server::router(tmp.path().to_path_buf(), None);
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/tickets")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let json = body_json(response).await;
    let rows = json.as_array().expect("array response");
    assert_eq!(rows.len(), 2);

    // Sorted by (priority, slug): rate-limit (priority 1) before auth (2).
    let rate_limit = &rows[0];
    assert_eq!(rate_limit["slug"], "rate-limit");
    assert_eq!(rate_limit["priority"], 1);
    assert_eq!(rate_limit["state"], "review");
    assert_eq!(rate_limit["title"], "Rate limit");
    assert_eq!(rate_limit["blockedBy"], serde_json::json!(["auth"]));

    let auth = &rows[1];
    assert_eq!(auth["slug"], "auth");
    assert_eq!(auth["priority"], 2);
    assert_eq!(auth["state"], "new");
    assert_eq!(auth["title"], "Auth overhaul");
    assert_eq!(auth["blockedBy"], serde_json::json!([]));
}

#[tokio::test]
async fn get_ticket_returns_full_ticket_with_needs_context() {
    let tmp = TempDir::new().unwrap();
    write_ticket(tmp.path(), "auth", AUTH_BODY);

    let app = kranz_server::router(tmp.path().to_path_buf(), None);
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/tickets/auth")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let json = body_json(response).await;
    assert_eq!(json["slug"], "auth");
    assert_eq!(json["title"], "Auth overhaul");
    assert_eq!(json["priority"], 2);
    assert_eq!(json["schedule"], "once");
    assert_eq!(json["blockedBy"], serde_json::json!([]));
    assert_eq!(json["goal"], "Rework auth.");
    assert_eq!(json["state"], "new");
    assert_eq!(
        json["needsContext"],
        serde_json::json!([
            "Which providers must stay supported?",
            "Should sessions survive the migration?"
        ])
    );
    // The wrongPlan key is always emitted — null without an escalation.
    assert_eq!(json["wrongPlan"], serde_json::Value::Null);
}

const WRONG_PLAN_BODY: &str = "\
---
title: Postgres migration
priority: 2
---

## Goal
Migrate the store to Postgres.

## Wrong plan (from orchestrator)
The store is SQLite, not Postgres — any plan on that premise is confidently wrong.
";

#[tokio::test]
async fn get_ticket_returns_full_ticket_with_wrong_plan() {
    let tmp = TempDir::new().unwrap();
    write_ticket(tmp.path(), "misframed", WRONG_PLAN_BODY);
    write_status(tmp.path(), "misframed", "wrong-plan");

    let app = kranz_server::router(tmp.path().to_path_buf(), None);
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/tickets/misframed")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let json = body_json(response).await;
    // The state wire is kebab-case and distinct from needs-context…
    assert_eq!(json["state"], "wrong-plan");
    // …and the escalation reason rides along, also distinct from needsContext.
    assert_eq!(
        json["wrongPlan"],
        "The store is SQLite, not Postgres — any plan on that premise is confidently wrong."
    );
    assert_eq!(json["needsContext"], serde_json::json!([]));
}

#[tokio::test]
async fn get_ticket_404s_for_a_missing_ticket() {
    let tmp = TempDir::new().unwrap();

    let app = kranz_server::router(tmp.path().to_path_buf(), None);
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/tickets/does-not-exist")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------------
// POST /api/tickets/:slug/draft and /approve (roadmap f-3-2)
// ---------------------------------------------------------------------------

const DOWNSTREAM_BODY: &str = "\
---
title: Downstream
priority: 2
blocked-by: [upstream]
---

## Goal
Ship the downstream feature.
";

const NO_BLOCKER_BODY: &str = "\
---
title: Standalone
priority: 2
---

## Goal
Ship it.
";

const CYCLE_A_BODY: &str = "\
---
title: A
priority: 2
blocked-by: [cycle-b]
---

## Goal
A.
";

const CYCLE_B_BODY: &str = "\
---
title: B
priority: 2
blocked-by: [cycle-a]
---

## Goal
B.
";

fn hosted_app(repo: &Path, token: &str) -> axum::Router {
    let backend: std::sync::Arc<dyn kranz_engine::backend::AgentBackend> =
        std::sync::Arc::new(kranz_engine::backend_mock::MockBackend::new());
    let host = kranz_server::MissionHost::with_backend(repo.to_path_buf(), backend);
    kranz_server::router_with_host(
        host,
        None,
        kranz_server::MutationAuthority::new(token).unwrap(),
    )
}

#[tokio::test]
async fn rest_ticket_mutations_draft_400s_for_a_bad_slug() {
    let tmp = TempDir::new().unwrap();
    let app = hosted_app(tmp.path(), "tok");
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tickets/..%2fescape/draft")
                .header("x-kranz-token", "tok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn rest_ticket_mutations_draft_404s_for_a_missing_ticket() {
    let tmp = TempDir::new().unwrap();
    let app = hosted_app(tmp.path(), "tok");
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tickets/does-not-exist/draft")
                .header("x-kranz-token", "tok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn rest_ticket_mutations_draft_returns_202_with_the_real_mission_id() {
    let Some(dir) = init_git_repo() else {
        return;
    };
    write_ticket(dir.path(), "standalone", NO_BLOCKER_BODY);

    let app = hosted_app(dir.path(), "tok");
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tickets/standalone/draft")
                .header("x-kranz-token", "tok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let json = body_json(response).await;
    let mission_id = json["missionId"].as_str().expect("missionId string");
    assert!(mission_id.starts_with("m-"), "{mission_id}");
    // Observable immediately: the planning mission was registered
    // synchronously, before the draft turns were spawned in the background.
    assert!(
        kranz_engine::paths::MissionPaths::new(dir.path(), mission_id)
            .events_file()
            .is_file(),
        "mission event log must exist synchronously"
    );
}

#[tokio::test]
async fn rest_ticket_mutations_require_a_valid_token() {
    let tmp = TempDir::new().unwrap();
    write_ticket(tmp.path(), "standalone", NO_BLOCKER_BODY);
    write_status(tmp.path(), "standalone", "review");

    let app = hosted_app(tmp.path(), "tok");

    let draft_response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tickets/standalone/draft")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(draft_response.status(), StatusCode::UNAUTHORIZED);

    let approve_response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tickets/standalone/approve")
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(approve_response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rest_ticket_mutations_approve_409s_naming_an_unsatisfied_blocker() {
    let tmp = TempDir::new().unwrap();
    write_ticket(tmp.path(), "downstream", DOWNSTREAM_BODY);
    Ticket::record_mission(tmp.path(), "downstream", "m-downstream").unwrap();
    Ticket::write_state(
        tmp.path(),
        "downstream",
        kranz_engine::ticket::TicketState::Review,
        None,
    )
    .unwrap();
    // "upstream" is never recorded as complete (no mission at all), so it is
    // unsatisfied.

    let app = hosted_app(tmp.path(), "tok");
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tickets/downstream/approve")
                .header("content-type", "application/json")
                .header("x-kranz-token", "tok")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let json = body_json(response).await;
    let message = json["error"].as_str().unwrap();
    assert!(message.contains("upstream"), "{message}");
}

#[tokio::test]
async fn rest_ticket_mutations_approve_force_overrides_an_unsatisfied_blocker() {
    let tmp = TempDir::new().unwrap();
    write_ticket(tmp.path(), "downstream", DOWNSTREAM_BODY);
    Ticket::record_mission(tmp.path(), "downstream", "m-downstream").unwrap();
    Ticket::write_state(
        tmp.path(),
        "downstream",
        kranz_engine::ticket::TicketState::Review,
        None,
    )
    .unwrap();

    let app = hosted_app(tmp.path(), "tok");
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tickets/downstream/approve")
                .header("content-type", "application/json")
                .header("x-kranz-token", "tok")
                .body(Body::from(r#"{"force":true}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json = body_json(response).await;
    assert_eq!(json["approved"], true);
    assert_eq!(json["missionId"], "m-downstream");
    assert_eq!(
        Ticket::read_state(tmp.path(), "downstream"),
        kranz_engine::ticket::TicketState::Queued
    );
}

/// Audit M5: a review surface sends the drafted mission it displayed. When
/// the ticket has been re-drafted since, the approve must refuse instead of
/// queueing a mission the operator never saw.
#[tokio::test]
async fn rest_ticket_approve_refuses_a_mission_other_than_the_one_reviewed() {
    let tmp = TempDir::new().unwrap();
    write_ticket(tmp.path(), "standalone", NO_BLOCKER_BODY);
    Ticket::record_mission(tmp.path(), "standalone", "m-reviewed").unwrap();
    Ticket::write_state(
        tmp.path(),
        "standalone",
        kranz_engine::ticket::TicketState::Review,
        None,
    )
    .unwrap();
    // Another surface re-drafts: the ticket now points at a different mission.
    Ticket::record_mission(tmp.path(), "standalone", "m-redrafted").unwrap();

    let app = hosted_app(tmp.path(), "tok");
    let approve = |body: &'static str| {
        Request::builder()
            .method("POST")
            .uri("/api/tickets/standalone/approve")
            .header("content-type", "application/json")
            .header("x-kranz-token", "tok")
            .body(Body::from(body))
            .unwrap()
    };

    let response = app
        .clone()
        .oneshot(approve(r#"{"force":false,"missionId":"m-reviewed"}"#))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let json = body_json(response).await;
    let message = json.to_string();
    assert!(message.contains("m-redrafted"), "{message}");
    assert_eq!(
        Ticket::read_state(tmp.path(), "standalone"),
        kranz_engine::ticket::TicketState::Review
    );
    assert!(kranz_engine::queue::list(tmp.path()).is_empty());

    // Naming the mission the ticket really points at queues it.
    let response = app
        .oneshot(approve(r#"{"force":false,"missionId":"m-redrafted"}"#))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_json(response).await["missionId"], "m-redrafted");
}

#[tokio::test]
async fn rest_ticket_mutations_approve_409s_on_a_cycle_even_with_force() {
    let tmp = TempDir::new().unwrap();
    write_ticket(tmp.path(), "cycle-a", CYCLE_A_BODY);
    write_ticket(tmp.path(), "cycle-b", CYCLE_B_BODY);
    Ticket::record_mission(tmp.path(), "cycle-a", "m-cycle-a").unwrap();
    Ticket::write_state(
        tmp.path(),
        "cycle-a",
        kranz_engine::ticket::TicketState::Review,
        None,
    )
    .unwrap();

    let app = hosted_app(tmp.path(), "tok");
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tickets/cycle-a/approve")
                .header("content-type", "application/json")
                .header("x-kranz-token", "tok")
                .body(Body::from(r#"{"force":true}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let json = body_json(response).await;
    let message = json["error"].as_str().unwrap();
    assert!(message.contains("cycle-a"), "{message}");
    assert!(message.contains("cycle-b"), "{message}");
    assert!(message.contains("blocked-by cycle"), "{message}");
}

// ---------------------------------------------------------------------------
// Server-assigned consent actor (f-2-1)
// ---------------------------------------------------------------------------

const SIGNAL_PROPOSAL_BODY: &str = "\
---
title: Signal proposal
priority: 1
signal: sig-rest-1
signal-proposal: unconsented
---

## Goal
Investigate the signal.
";

#[tokio::test]
async fn consent_actor_is_assigned_by_the_server() {
    let Some(dir) = init_git_repo() else {
        return;
    };
    write_ticket(dir.path(), "signal-proposal", SIGNAL_PROPOSAL_BODY);

    let app = hosted_app(dir.path(), "tok");
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tickets/signal-proposal/draft")
                .header("content-type", "application/json")
                .header("x-kranz-token", "tok")
                .body(Body::from(json!({ "consentSignal": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);

    let signals_response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/signals")
                .header("x-kranz-token", "tok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(signals_response.status(), StatusCode::OK);
    let signals_json = body_json(signals_response).await;
    let signals = signals_json["signals"].as_array().unwrap();
    let entry = signals
        .iter()
        .find(|s| s["ticketSlug"].as_str() == Some("signal-proposal"))
        .expect("signal entry for the consented ticket");
    assert_eq!(entry["consentedBy"], "serve:mutation-capability");
}

#[tokio::test]
async fn consent_actor_forged_by_the_client_is_refused_422_and_writes_nothing() {
    let Some(dir) = init_git_repo() else {
        return;
    };
    write_ticket(dir.path(), "signal-proposal", SIGNAL_PROPOSAL_BODY);

    let app = hosted_app(dir.path(), "tok");
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tickets/signal-proposal/draft")
                .header("content-type", "application/json")
                .header("x-kranz-token", "tok")
                .body(Body::from(
                    json!({ "consentSignal": true, "actor": "slack:forged" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json = body_json(response).await;
    assert_eq!(json["error"], "consent actor is assigned by the server");

    assert_eq!(
        ledger_line_count(dir.path()),
        0,
        "a refused forged-actor request must not append to the ledger"
    );
    let ticket = Ticket::load(&Ticket::tickets_dir(dir.path()).join("signal-proposal.md")).unwrap();
    assert!(
        ticket.is_unconsented_signal_proposal(),
        "the ticket must stay unconsented after a refused draft"
    );
    assert!(kranz_engine::paths::MissionPaths::list_missions(dir.path()).is_empty());
}

fn ledger_line_count(root: &Path) -> usize {
    let ledger_path = root.join(".kranz/signals/ledger.jsonl");
    match std::fs::read_to_string(&ledger_path) {
        Ok(contents) => contents.lines().filter(|l| !l.trim().is_empty()).count(),
        Err(_) => 0,
    }
}

// ---------------------------------------------------------------------------
// Single-start draft claim (f-2-1)
// ---------------------------------------------------------------------------

#[cfg(unix)]
fn hosted_app_with_backend(
    repo: &Path,
    token: &str,
) -> (
    axum::Router,
    std::sync::Arc<kranz_server::MissionHost>,
    std::sync::Arc<kranz_engine::backend_mock::MockBackend>,
) {
    let mock = std::sync::Arc::new(kranz_engine::backend_mock::MockBackend::new());
    let backend: std::sync::Arc<dyn kranz_engine::backend::AgentBackend> = mock.clone();
    let host = std::sync::Arc::new(kranz_server::MissionHost::with_backend(
        repo.to_path_buf(),
        backend,
    ));
    let app = kranz_server::router_with_shared_host(
        host.clone(),
        None,
        kranz_server::MutationAuthority::new(token).unwrap(),
    );
    (app, host, mock)
}

/// Make `<root>/.kranz/config.json` a FIFO so a draft request's
/// `config::load` (which runs after the state check and before the
/// `TicketState::Drafting` write) blocks until a helper thread opens it for
/// writing. `#[cfg(unix)]`-only: `mkfifo` has no portable Windows equivalent.
#[cfg(unix)]
fn make_config_fifo(root: &Path) -> std::path::PathBuf {
    let kranz_dir = root.join(".kranz");
    std::fs::create_dir_all(&kranz_dir).unwrap();
    let fifo_path = kranz_dir.join("config.json");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo_path)
        .status()
        .expect("spawn mkfifo");
    assert!(status.success(), "mkfifo failed");
    fifo_path
}

/// Deterministic handshake with the config FIFO's reader side, plus a
/// `Drop` guard so an early `assert!`/`.expect()` panic still releases any
/// stalled reader instead of leaving it (and the test's multi-thread
/// runtime, which waits for its worker threads on drop) parked forever.
#[cfg(unix)]
struct FifoRelease {
    fifo_path: std::path::PathBuf,
    writer: Option<std::fs::File>,
    released: bool,
}

#[cfg(unix)]
impl FifoRelease {
    fn new(fifo_path: std::path::PathBuf) -> Self {
        Self {
            fifo_path,
            writer: None,
            released: false,
        }
    }

    /// Bounded, non-blocking probe for the FIFO's reader side. Opening a
    /// FIFO for writing fails with `ENXIO` until some process holds it open
    /// for reading, so success here proves request 1 is actually parked in
    /// its synchronous `config::load` read — replacing a fixed sleep with a
    /// wait for the real condition. Keeps the opened writer so `release`
    /// can reuse it without a second probe.
    fn wait_for_reader(&mut self) {
        use std::os::unix::fs::OpenOptionsExt;
        #[cfg(target_os = "macos")]
        const O_NONBLOCK: i32 = 0x0004;
        #[cfg(target_os = "linux")]
        const O_NONBLOCK: i32 = 0o4000;

        let start = std::time::Instant::now();
        loop {
            match std::fs::OpenOptions::new()
                .write(true)
                .custom_flags(O_NONBLOCK)
                .open(&self.fifo_path)
            {
                Ok(file) => {
                    self.writer = Some(file);
                    return;
                }
                Err(err) => {
                    assert!(
                        start.elapsed() < std::time::Duration::from_secs(5),
                        "request 1 never opened the config FIFO for reading: {err}"
                    );
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
        }
    }

    /// Writes the config body, releasing the stalled reader. Idempotent, so
    /// both an explicit call and the `Drop` fallback can call it safely. If
    /// no writer was probed yet (an early panic before `wait_for_reader`),
    /// falls back to a bounded helper thread that opens and writes blind —
    /// best-effort, since this path may itself run during an unwind.
    fn release(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        if let Some(mut writer) = self.writer.take() {
            use std::io::Write;
            let _ = writer.write_all(b"{}");
            return;
        }
        let fifo_path = self.fifo_path.clone();
        let handle = std::thread::spawn(move || {
            let _ = std::fs::write(&fifo_path, b"{}");
        });
        let start = std::time::Instant::now();
        loop {
            if handle.is_finished() {
                let _ = handle.join();
                return;
            }
            if start.elapsed() > std::time::Duration::from_secs(5) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

#[cfg(unix)]
impl Drop for FifoRelease {
    fn drop(&mut self) {
        self.release();
    }
}

/// Runs `body` on a dedicated multi-thread runtime whose shutdown is bounded
/// to 2s. On the mission base code, `draft_async`'s inline synchronous
/// `config::load` means a worker thread parked in a kernel read on the
/// config FIFO can outlive the `"must not hang"` timeout panic; the default
/// `#[tokio::test]` runtime drop waits unboundedly for every worker thread
/// during unwind, which turns that panic into a hang instead of a failure.
/// `shutdown_timeout` caps that wait so the panic actually surfaces and the
/// process exits; any thread still stuck in the kernel read dies with it.
#[cfg(unix)]
fn run_bounded_multi_thread<F: std::future::Future<Output = ()>>(body: F) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .unwrap();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rt.block_on(body)));
    rt.shutdown_timeout(std::time::Duration::from_secs(2));
    if let Err(panic) = outcome {
        std::panic::resume_unwind(panic)
    }
}

#[cfg(unix)]
#[test]
fn draft_once_second_concurrent_request_gets_409_not_a_second_mission() {
    let Some(dir) = init_git_repo() else {
        return;
    };
    // `dir` stays owned out here and is removed only after the runtime has
    // shut down: an accepted draft keeps writing under the repo from a
    // background task, and removing the directory while that task is still
    // running can leave it behind.
    let root = dir.path().to_path_buf();
    run_bounded_multi_thread(async move {
        write_ticket(&root, "standalone", NO_BLOCKER_BODY);
        let fifo_path = make_config_fifo(&root);
        let mut release_guard = FifoRelease::new(fifo_path);

        let (app, host, mock) = hosted_app_with_backend(&root, "tok");

        let app1 = app.clone();
        let first = tokio::spawn(async move {
            app1.oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/tickets/standalone/draft")
                    .header("x-kranz-token", "tok")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
        });

        // Everything before the config-FIFO read (claim, slug validation, state
        // check, ticket load/consent check) is synchronous and fast; wait for
        // request 1 to have actually parked in its config read, rather than
        // hoping a fixed sleep was long enough.
        release_guard.wait_for_reader();

        // The Slack bridge calls this synchronous API on the same host.
        // It must lose the same claim before reaching the blocked config.
        let slack = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            host.draft("standalone", false),
        )
        .await
        .expect("Slack draft must not hang")
        .unwrap_err();
        assert_eq!(slack.status, StatusCode::CONFLICT);

        let app2 = app.clone();
        let second_task = tokio::spawn(async move {
            app2.oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/tickets/standalone/draft")
                    .header("x-kranz-token", "tok")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
        });
        let second = tokio::time::timeout(std::time::Duration::from_secs(5), second_task)
            .await
            .expect("second concurrent draft request must not hang")
            .unwrap()
            .unwrap();
        assert_eq!(second.status(), StatusCode::CONFLICT);

        release_guard.release();

        let first_response = tokio::time::timeout(std::time::Duration::from_secs(5), first)
            .await
            .expect("first draft request must not hang")
            .unwrap()
            .unwrap();
        assert_eq!(first_response.status(), StatusCode::ACCEPTED);

        assert_eq!(
            kranz_engine::paths::MissionPaths::list_missions(&root).len(),
            1,
            "exactly one mission must have been created"
        );
        assert!(
            mock.started_specs().len() <= 1,
            "at most one backend session must have started"
        );
    });
}

#[cfg(unix)]
#[test]
fn draft_once_concurrent_consent_requests_record_exactly_one_consented() {
    let Some(dir) = init_git_repo() else {
        return;
    };
    // `dir` stays owned out here and is removed only after the runtime has
    // shut down: an accepted draft keeps writing under the repo from a
    // background task, and removing the directory while that task is still
    // running can leave it behind.
    let root = dir.path().to_path_buf();
    run_bounded_multi_thread(async move {
        write_ticket(&root, "signal-proposal", SIGNAL_PROPOSAL_BODY);
        let fifo_path = make_config_fifo(&root);
        let mut release_guard = FifoRelease::new(fifo_path);

        let (app, _host, _mock) = hosted_app_with_backend(&root, "tok");

        let app1 = app.clone();
        let first = tokio::spawn(async move {
            app1.oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/tickets/signal-proposal/draft")
                    .header("content-type", "application/json")
                    .header("x-kranz-token", "tok")
                    .body(Body::from(json!({ "consentSignal": true }).to_string()))
                    .unwrap(),
            )
            .await
        });

        release_guard.wait_for_reader();

        let app2 = app.clone();
        let second_task = tokio::spawn(async move {
            app2.oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/tickets/signal-proposal/draft")
                    .header("content-type", "application/json")
                    .header("x-kranz-token", "tok")
                    .body(Body::from(json!({ "consentSignal": true }).to_string()))
                    .unwrap(),
            )
            .await
        });
        let second = tokio::time::timeout(std::time::Duration::from_secs(5), second_task)
            .await
            .expect("second concurrent draft request must not hang")
            .unwrap()
            .unwrap();
        assert_eq!(second.status(), StatusCode::CONFLICT);

        release_guard.release();

        let first_response = tokio::time::timeout(std::time::Duration::from_secs(5), first)
            .await
            .expect("first draft request must not hang")
            .unwrap()
            .unwrap();
        assert_eq!(first_response.status(), StatusCode::ACCEPTED);

        let entries = kranz_engine::signals::ledger::SignalLedger::read_entries(&root).unwrap();
        let consented = entries
            .iter()
            .filter(|e| {
                matches!(
                    e.record,
                    kranz_engine::signals::ledger::SignalRecordKind::Consented { .. }
                )
            })
            .count();
        assert_eq!(
            consented, 1,
            "exactly one Consented ledger record must exist, got {consented}"
        );
    });
}

// ---------------------------------------------------------------------------
// isBlocked projection (f-1-1)
// ---------------------------------------------------------------------------

const CHILD_BODY: &str = "\
---
title: Child
priority: 2
blocked-by: [parent]
---

## Goal
Ship the child feature.
";

const PARENT_BODY: &str = "\
---
title: Parent
priority: 2
---

## Goal
Ship the parent feature.
";

/// Writes a minimal events.jsonl for `mission_id` that folds to
/// `MissionStatus::Complete` (MissionCreated then MissionCompleted), mirroring
/// `write_mission_events` in `crates/engine/tests/ticket_queue_test.rs`.
fn write_complete_mission_events(root: &Path, mission_id: &str) {
    use kranz_engine::events::{Event, EventKind};
    use kranz_engine::types::MissionConfig;

    let paths = kranz_engine::paths::MissionPaths::new(root, mission_id);
    let dir = paths.events_file().parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&dir).unwrap();

    let ts = Timestamp::now();
    let events = [
        Event {
            seq: 1,
            ts,
            mission_id: mission_id.to_string(),
            kind: EventKind::MissionCreated {
                goal: "do the thing".to_string(),
                base_branch: "main".to_string(),
                mission_branch: format!("kranz/mission-{mission_id}"),
                config: MissionConfig::default(),
            },
        },
        Event {
            seq: 2,
            ts,
            mission_id: mission_id.to_string(),
            kind: EventKind::MissionCompleted {},
        },
    ];

    let body: String = events
        .iter()
        .map(|e| serde_json::to_string(e).unwrap())
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(paths.events_file(), body).unwrap();
}

#[tokio::test]
async fn list_tickets_is_blocked_false_when_blocker_mission_complete() {
    let tmp = TempDir::new().unwrap();
    write_ticket(tmp.path(), "child", CHILD_BODY);
    write_status(tmp.path(), "child", "done");
    write_ticket(tmp.path(), "parent", PARENT_BODY);
    write_status(tmp.path(), "parent", "done");
    Ticket::record_mission(tmp.path(), "parent", "m-parent").unwrap();
    write_complete_mission_events(tmp.path(), "m-parent");

    let app = kranz_server::router(tmp.path().to_path_buf(), None);
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/tickets")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let json = body_json(response).await;
    let rows = json.as_array().expect("array response");
    let child = rows
        .iter()
        .find(|r| r["slug"] == "child")
        .expect("child row present");
    assert_eq!(child["isBlocked"], false);
    assert_eq!(child["blockedBy"], serde_json::json!(["parent"]));
}

#[tokio::test]
async fn list_tickets_is_blocked_true_when_blocker_mission_absent() {
    let tmp = TempDir::new().unwrap();
    write_ticket(tmp.path(), "child", CHILD_BODY);
    write_status(tmp.path(), "child", "done");
    write_ticket(tmp.path(), "parent", PARENT_BODY);
    // No mission recorded/linked for "parent" — unsatisfied.

    let app = kranz_server::router(tmp.path().to_path_buf(), None);
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/tickets")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let json = body_json(response).await;
    let rows = json.as_array().expect("array response");
    let child = rows
        .iter()
        .find(|r| r["slug"] == "child")
        .expect("child row present");
    assert_eq!(child["isBlocked"], true);
    assert_eq!(child["blockedBy"], serde_json::json!(["parent"]));
}

#[tokio::test]
async fn get_ticket_400s_for_a_traversal_slug() {
    let tmp = TempDir::new().unwrap();

    let app = kranz_server::router(tmp.path().to_path_buf(), None);
    // `..%2f` percent-decodes to `../`; axum decodes path segments before
    // routing, so this must be rejected by `Ticket::ensure_valid_slug` at
    // the boundary rather than ever touching the filesystem.
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/tickets/..%2fescape")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
