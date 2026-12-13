//! `POST /api/hooks/github` end-to-end (design D-F, ticket
//! `trigger-ci-pr-fix-mission`): signature verification, repo matching, the
//! event allowlist, dedup, consent-gated queueing, and the never-land
//! invariant — driven through the real router (mutation-token gate ARMED;
//! hook requests authenticate via HMAC instead) with the engine's mock
//! backend, mirroring the wiring conventions of `tickets_host.rs`. All tests
//! are `ghook_`-prefixed for the contract filter.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::Response;
use axum::Router;
use http_body_util::BodyExt;
use kranz_engine::backend::AgentBackend;
use kranz_engine::backend_mock::{mock_init, mock_result_text, mock_text, MockBackend, MockScript};
use kranz_engine::event_log::EventLog;
use kranz_engine::paths::MissionPaths;
use kranz_engine::ticket::{Ticket, TicketState};
use kranz_engine::timestamp::Timestamp;
use kranz_engine::types::MissionStatus;
use kranz_server::MissionHost;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Once};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tower::ServiceExt;

const SECRET: &str = "whsec-test";

// ---------------------------------------------------------------------------
// Git fixtures (same isolation discipline as tickets_host.rs)
// ---------------------------------------------------------------------------

static ENV_ISOLATION: Once = Once::new();

fn isolate_git_env() {
    ENV_ISOLATION.call_once(|| {
        let missing = std::env::temp_dir().join(format!(
            "kranz-hooks-server-test-no-config-{}",
            std::process::id()
        ));
        std::env::set_var("GIT_CONFIG_GLOBAL", &missing);
        std::env::set_var("GIT_CONFIG_SYSTEM", &missing);
        if let Ok(ceiling) = std::fs::canonicalize(std::env::temp_dir()) {
            std::env::set_var("GIT_CEILING_DIRECTORIES", ceiling);
        }
        // Keep the real ~/.kranz/config.json (and its potential `hooks` key)
        // out of load_hooks.
        let home = std::env::temp_dir().join(format!(
            "kranz-hooks-server-test-home-{}",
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

fn setup() -> bool {
    isolate_git_env();
    if git_available() {
        true
    } else {
        kranz_engine::test_capability::skip(
            kranz_engine::test_capability::capability::GIT,
            "git is not on PATH",
        );
        false
    }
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

/// Fresh repo on `main` with one seed commit and an `origin` remote pointing
/// at `octo/hello` on GitHub (the identity the hook route matches against).
fn init_repo() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("create tempdir");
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
    let root = std::fs::canonicalize(dir.path()).expect("canonicalize repo root");
    raw_git(
        &root,
        &["remote", "add", "origin", "git@github.com:octo/hello.git"],
    );
    (dir, root)
}

/// Repo + `hooks.secret` config; `None` leaves the route unconfigured (the
/// refuse-closed case).
fn init_hook_repo(secret: Option<&str>) -> (TempDir, PathBuf) {
    let (dir, root) = init_repo();
    if let Some(secret) = secret {
        std::fs::create_dir_all(root.join(".kranz")).unwrap();
        update_operator_hooks(|value| {
            value["hooksByRepository"][root.to_str().unwrap()] =
                json!({"secret":secret,"allowUsers":["reviewer"]});
        });
    }
    (dir, root)
}

// ---------------------------------------------------------------------------
// Router harness (mutation token ARMED; hook requests carry no token)
// ---------------------------------------------------------------------------

fn orch_script(replies: Vec<String>) -> MockScript {
    MockScript::streaming(vec![mock_init("orch-session"), mock_result_text("ready")]).responding(
        replies
            .iter()
            .map(|reply| vec![mock_text(reply), mock_result_text(reply)])
            .collect(),
    )
}

fn plan_json(goal: &str) -> String {
    json!({
        "goal": goal,
        "validationContract": [],
        "milestones": [{
            "title": "M1",
            "features": [{
                "title": "F1",
                "spec": "do it",
                "validationCriteria": ["works"]
            }]
        }]
    })
    .to_string()
}

/// One scripted draft (planning turn + plan) per hook call the test makes.
fn hook_app(root: &Path, drafts: usize) -> Router {
    let scripts: Vec<MockScript> = (0..drafts)
        .map(|_| {
            orch_script(vec![
                "seeded, thinking...".to_string(),
                plan_json("fix the trigger"),
            ])
        })
        .collect();
    let backend: Arc<dyn AgentBackend> = Arc::new(MockBackend::with_scripts(scripts));
    let host = MissionHost::with_backend(root.to_path_buf(), backend);
    kranz_server::router_with_host(
        host,
        None,
        kranz_server::MutationAuthority::new("tok").unwrap(),
    )
}

// ---------------------------------------------------------------------------
// Request helpers — note: NO x-kranz-token is ever set on hook requests
// ---------------------------------------------------------------------------

fn sign(secret: &str, body: &str) -> String {
    format!(
        "sha256={}",
        kranz_engine::hooks::hmac_sha256_hex(secret.as_bytes(), body.as_bytes())
    )
}

fn hook_post(event: &str, sign_with: Option<&str>, body: &Value) -> Request<Body> {
    raw_hook_post(event, sign_with, body.to_string())
}

fn raw_hook_post(event: &str, sign_with: Option<&str>, text: String) -> Request<Body> {
    let mut builder = Request::builder()
        .method("POST")
        .uri("/api/hooks/github")
        .header("content-type", "application/json")
        .header("x-github-event", event);
    if let Some(secret) = sign_with {
        builder = builder.header("x-hub-signature-256", sign(secret, &text));
    }
    builder.body(Body::from(text)).unwrap()
}

async fn body_json(response: Response) -> Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

/// Wait for the background draft to reach a terminal ticket state (Review /
/// Queued / NeedsContext …). A draft that errors rolls back to New; the
/// deadline returns that honestly instead of hanging.
async fn wait_ticket_terminal(root: &Path, slug: &str) -> TicketState {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let state = Ticket::read_state(root, slug);
        if !matches!(state, TicketState::New | TicketState::Drafting) || Instant::now() >= deadline
        {
            return state;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

fn trigger_tickets_in(repo: &Path) -> Vec<String> {
    Ticket::list(repo)
        .iter()
        .map(|t| t.slug.clone())
        .filter(|s| s.starts_with("trigger-"))
        .collect()
}

fn mission_status(repo: &Path, mission_id: &str) -> MissionStatus {
    let paths = MissionPaths::new(repo, mission_id);
    let events = EventLog::read_events(&paths.events_file()).unwrap();
    kranz_engine::reducer::fold(&events).unwrap().mission.status
}

/// `hooks.autoQueue` lives in the global layer, which every test in this
/// binary shares. The two tests that depend on its value hold this lock while
/// they set it and drive their request; no other test reads the key's effect.
static AUTO_QUEUE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn set_operator_auto_queue(enabled: bool) {
    update_operator_hooks(|value| value["hooks"]["autoQueue"] = json!(enabled));
}

fn update_operator_hooks(edit: impl FnOnce(&mut Value)) {
    static WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = WRITER.lock().unwrap();
    let global = kranz_engine::paths::global_config().unwrap();
    std::fs::create_dir_all(global.parent().unwrap()).unwrap();
    let mut value: Value = if global.exists() {
        serde_json::from_slice(&std::fs::read(&global).unwrap()).unwrap()
    } else {
        json!({})
    };
    edit(&mut value);
    let staged = global.with_extension("json.tmp");
    std::fs::write(&staged, value.to_string()).unwrap();
    std::fs::rename(&staged, &global).unwrap();
}

// ---------------------------------------------------------------------------
// Payload fixtures
// ---------------------------------------------------------------------------

fn workflow_run_payload(conclusion: &str, head_branch: &str) -> Value {
    json!({
        "action": "completed",
        "workflow_run": {
            "id": 9876543210_u64,
            "name": "gates",
            "head_branch": head_branch,
            "head_repository": { "full_name": "octo/hello" },
            "head_sha": "0123456789abcdef0123456789abcdef01234567",
            "conclusion": conclusion,
            "html_url": "https://github.com/octo/hello/actions/runs/9876543210",
            "actor": { "login": "octocat" }
        },
        "repository": { "full_name": "octo/hello", "default_branch": "main" },
        "sender": { "login": "octocat" }
    })
}

fn pr_comment_payload(body: &str) -> Value {
    json!({
        "action": "created",
        "issue": { "number": 42, "pull_request": { "html_url": "https://github.com/octo/hello/pull/42" } },
        "comment": {
            "body": body,
            "html_url": "https://github.com/octo/hello/pull/42#issuecomment-7",
            "user": { "login": "reviewer" }
        },
        "repository": { "full_name": "octo/hello", "default_branch": "main" },
        "sender": { "login": "reviewer" }
    })
}

// ---------------------------------------------------------------------------
// Accepted triggers
// ---------------------------------------------------------------------------

/// Audit M23: a failing run past the hourly limit is refused with 429 and
/// starts nothing; a repeat of a run that already has a ticket still reports
/// as a duplicate.
#[tokio::test]
async fn ghook_ci_failures_past_the_hourly_limit_are_refused() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_hook_repo(Some(SECRET));
    let app = hook_app(&root, 0);
    let tickets = Ticket::tickets_dir(&root);
    std::fs::create_dir_all(&tickets).unwrap();
    for id in 1..=kranz_engine::hooks::DEFAULT_CI_DRAFTS_PER_HOUR {
        std::fs::write(
            tickets.join(format!("trigger-ci-{id}.md")),
            "---\ntitle: earlier failure\n---\n\n## Goal\nfix it\n",
        )
        .unwrap();
    }

    let response = app
        .clone()
        .oneshot(hook_post(
            "workflow_run",
            Some(SECRET),
            &workflow_run_payload("failure", "main"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    let body = body_json(response).await;
    assert_eq!(body["outcome"], "rate-limited");
    assert!(!tickets.join("trigger-ci-9876543210.md").exists());
    assert!(MissionPaths::list_missions(&root).is_empty());

    let mut repeat = workflow_run_payload("failure", "main");
    repeat["workflow_run"]["id"] = json!(1);
    let response = app
        .oneshot(hook_post("workflow_run", Some(SECRET), &repeat))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(body_json(response).await["outcome"], "duplicate");
}

#[tokio::test]
async fn ghook_ci_failure_drafts_one_ticket_and_second_event_dedupes() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_hook_repo(Some(SECRET));
    let app = hook_app(&root, 1);
    let payload = workflow_run_payload("failure", "main");

    let response = app
        .clone()
        .oneshot(hook_post("workflow_run", Some(SECRET), &payload))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let body = body_json(response).await;
    assert_eq!(body["outcome"], "drafted");
    assert_eq!(body["ticketSlug"], "trigger-ci-9876543210");
    assert_eq!(body["queued"], false);
    let mission_id = body["missionId"].as_str().unwrap().to_string();

    // The draft runs through the normal pipeline and parks for review.
    let slug = "trigger-ci-9876543210";
    assert_eq!(wait_ticket_terminal(&root, slug).await, TicketState::Review);
    assert_eq!(mission_status(&root, &mission_id), MissionStatus::Approved);

    // Provenance: frontmatter trigger field + body source/actor/consent.
    let ticket = Ticket::load(&Ticket::tickets_dir(&root).join(format!("{slug}.md"))).unwrap();
    assert_eq!(ticket.trigger.as_deref(), Some("ci-failure"));
    assert!(ticket
        .raw_body
        .contains("Source: https://github.com/octo/hello/actions/runs/9876543210"));
    assert!(ticket.raw_body.contains("Actor: octocat"));
    assert!(ticket.raw_body.contains("Consent: draft-only"));

    // A second event for the same run is a no-op: no second ticket, no
    // second mission.
    let response = app
        .oneshot(hook_post("workflow_run", Some(SECRET), &payload))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let body = body_json(response).await;
    assert_eq!(body["outcome"], "duplicate");
    assert_eq!(body["ticketSlug"], slug);
    assert!(body.get("missionId").is_none());

    assert_eq!(trigger_tickets_in(&root), vec![slug.to_string()]);
    assert_eq!(MissionPaths::list_missions(&root), vec![mission_id]);
}

#[tokio::test]
async fn ghook_signed_outsider_comment_cannot_draft_or_queue_work() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_hook_repo(Some(SECRET));
    let app = hook_app(&root, 0);
    let mut payload = pr_comment_payload("kranz:fix-and-queue");
    payload["comment"]["user"]["login"] = json!("outsider");
    payload["comment"]["author_association"] = json!("NONE");
    let response = app
        .oneshot(hook_post("issue_comment", Some(SECRET), &payload))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(body_json(response).await["outcome"], "ignored");
    assert!(trigger_tickets_in(&root).is_empty());
    assert!(MissionPaths::list_missions(&root).is_empty());
    assert!(kranz_engine::queue::list(&root).is_empty());
}

#[tokio::test]
async fn ghook_fix_label_comment_drafts_ticket_for_review() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_hook_repo(Some(SECRET));
    let app = hook_app(&root, 1);

    let response = app
        .oneshot(hook_post(
            "issue_comment",
            Some(SECRET),
            &pr_comment_payload("kranz:fix the flaky test"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let body = body_json(response).await;
    assert_eq!(body["outcome"], "drafted");
    assert_eq!(body["ticketSlug"], "trigger-pr-42");
    assert_eq!(body["queued"], false);

    let slug = "trigger-pr-42";
    assert_eq!(wait_ticket_terminal(&root, slug).await, TicketState::Review);
    // Draft-only consent: nothing is queued.
    assert!(kranz_engine::queue::list(&root).is_empty());

    let ticket = Ticket::load(&Ticket::tickets_dir(&root).join(format!("{slug}.md"))).unwrap();
    assert_eq!(ticket.trigger.as_deref(), Some("pr-comment"));
    assert!(ticket
        .raw_body
        .contains("Source: https://github.com/octo/hello/pull/42#issuecomment-7"));
    assert!(ticket.raw_body.contains("Actor: reviewer"));
    assert!(ticket.raw_body.contains("Consent: draft-only"));
}

#[tokio::test]
async fn ghook_fix_and_queue_label_drafts_and_queues_without_running() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_hook_repo(Some(SECRET));
    let app = hook_app(&root, 1);

    let _auto_queue = AUTO_QUEUE.lock().await;
    set_operator_auto_queue(true);
    let response = app
        .oneshot(hook_post(
            "issue_comment",
            Some(SECRET),
            &pr_comment_payload("kranz:fix-and-queue the flaky test"),
        ))
        .await
        .unwrap();
    set_operator_auto_queue(false);
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let body = body_json(response).await;
    assert_eq!(body["outcome"], "drafted");
    assert_eq!(body["queued"], true);
    let mission_id = body["missionId"].as_str().unwrap().to_string();

    let slug = "trigger-pr-42";
    assert_eq!(wait_ticket_terminal(&root, slug).await, TicketState::Queued);

    // The queue holds exactly the drafted mission…
    let entries = kranz_engine::queue::list(&root);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].mission_id, mission_id);
    assert_eq!(entries[0].ticket_slug.as_deref(), Some(slug));

    // …and the mission is NOT running: plan approved (through the normal
    // draft-time approval), but no run activity — only `kranz work` starts
    // it.
    assert_eq!(mission_status(&root, &mission_id), MissionStatus::Approved);

    // Pre-consent is on the record.
    let ticket = Ticket::load(&Ticket::tickets_dir(&root).join(format!("{slug}.md"))).unwrap();
    assert!(ticket.raw_body.contains("Consent: fix-and-queue"));
}

/// Audit M1: the queue label alone must not put an unreviewed plan in the
/// queue. Without the operator's global `hooks.autoQueue` the draft parks for
/// review, and a repository file cannot supply that key.
#[tokio::test]
async fn ghook_queue_label_parks_for_review_unless_the_operator_enabled_auto_queue() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_hook_repo(Some(SECRET));
    let app = hook_app(&root, 1);

    let _auto_queue = AUTO_QUEUE.lock().await;
    set_operator_auto_queue(false);
    let response = app
        .oneshot(hook_post(
            "issue_comment",
            Some(SECRET),
            &pr_comment_payload("kranz:fix-and-queue the flaky test"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let body = body_json(response).await;
    assert_eq!(body["outcome"], "drafted");
    assert_eq!(body["queued"], false);

    let slug = "trigger-pr-42";
    assert_eq!(wait_ticket_terminal(&root, slug).await, TicketState::Review);
    assert!(kranz_engine::queue::list(&root).is_empty());
    let ticket = Ticket::load(&Ticket::tickets_dir(&root).join(format!("{slug}.md"))).unwrap();
    assert!(ticket
        .raw_body
        .contains("Consent: fix-and-queue-not-enabled"));

    // The repository's own config file cannot turn it on.
    std::fs::write(
        root.join(".kranz").join("config.json"),
        json!({ "hooks": { "secret": SECRET, "allowUsers": ["reviewer"], "autoQueue": true } })
            .to_string(),
    )
    .unwrap();
    let response = hook_app(&root, 0)
        .oneshot(hook_post(
            "issue_comment",
            Some(SECRET),
            &pr_comment_payload("kranz:fix-and-queue again"),
        ))
        .await
        .unwrap();
    assert!(response.status().is_client_error() || response.status().is_server_error());
    assert!(kranz_engine::queue::list(&root).is_empty());
}

// ---------------------------------------------------------------------------
// Refusals (closed) and ignores
// ---------------------------------------------------------------------------

#[tokio::test]
async fn ghook_only_parses_one_bounded_object_after_authentication() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_hook_repo(Some(SECRET));
    let app = hook_app(&root, 0);
    let unsigned = raw_hook_post("workflow_run", None, "invalid".into());
    assert_eq!(
        app.clone().oneshot(unsigned).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );

    for body in [
        String::new(),
        "[]".into(),
        r#""private-input""#.into(),
        "{} {}".into(),
        r#"{"repository":{"full_name":"one","full_name":"two"}}"#.into(),
        format!(r#"{{"nested":{}0{}}}"#, "[".repeat(150), "]".repeat(150)),
    ] {
        let request = raw_hook_post("workflow_run", Some(SECRET), body);
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert!(!body_json(response)
            .await
            .to_string()
            .contains("private-input"));
    }
    let oversized = format!("{}{{}}", " ".repeat(2 * 1024 * 1024));
    let request = raw_hook_post("workflow_run", Some(SECRET), oversized);
    assert_eq!(
        app.oneshot(request).await.unwrap().status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert!(trigger_tickets_in(&root).is_empty());
    assert!(MissionPaths::list_missions(&root).is_empty());
}

#[tokio::test]
async fn ghook_bad_signature_is_401_and_drafts_nothing() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_hook_repo(Some(SECRET));
    let app = hook_app(&root, 0);

    let response = app
        .oneshot(hook_post(
            "workflow_run",
            Some("whsec-WRONG"),
            &workflow_run_payload("failure", "main"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(trigger_tickets_in(&root).is_empty());
    assert!(MissionPaths::list_missions(&root).is_empty());
}

#[tokio::test]
async fn ghook_absent_secret_refuses_closed_403() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_hook_repo(None);
    let app = hook_app(&root, 0);

    // Even a well-formed signature header cannot open an unconfigured route.
    let response = app
        .clone()
        .oneshot(hook_post(
            "workflow_run",
            Some(SECRET),
            &workflow_run_payload("failure", "main"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    // …and an unsigned request gets the same closed refusal.
    let response = app
        .oneshot(hook_post(
            "workflow_run",
            None,
            &workflow_run_payload("failure", "main"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    assert!(trigger_tickets_in(&root).is_empty());
    assert!(MissionPaths::list_missions(&root).is_empty());
}

#[tokio::test]
async fn ghook_wrong_repo_is_403_and_drafts_nothing() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_hook_repo(Some(SECRET));
    let app = hook_app(&root, 0);

    let mut payload = workflow_run_payload("failure", "main");
    payload["repository"]["full_name"] = json!("octo/other");
    let response = app
        .oneshot(hook_post("workflow_run", Some(SECRET), &payload))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(trigger_tickets_in(&root).is_empty());
    assert!(MissionPaths::list_missions(&root).is_empty());
}

#[tokio::test]
async fn ghook_unallowlisted_event_and_non_failure_run_are_202_ignored() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_hook_repo(Some(SECRET));
    let app = hook_app(&root, 0);

    // A `push` event is not in the allowlist.
    let response = app
        .clone()
        .oneshot(hook_post(
            "push",
            Some(SECRET),
            &json!({ "ref": "refs/heads/main", "repository": { "full_name": "octo/hello" } }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(body_json(response).await["outcome"], "ignored");

    // A successful workflow run matches no trigger rule.
    let response = app
        .oneshot(hook_post(
            "workflow_run",
            Some(SECRET),
            &workflow_run_payload("success", "main"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(body_json(response).await["outcome"], "ignored");

    assert!(trigger_tickets_in(&root).is_empty());
    assert!(MissionPaths::list_missions(&root).is_empty());
}

// ---------------------------------------------------------------------------
// Authority and the never-land invariant
// ---------------------------------------------------------------------------

#[tokio::test]
async fn ghook_token_gate_still_arms_every_other_post_route() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_hook_repo(Some(SECRET));
    let app = hook_app(&root, 1);

    // The hook route passes WITHOUT the mutation token (HMAC is its
    // authority)…
    let response = app
        .clone()
        .oneshot(hook_post(
            "workflow_run",
            Some(SECRET),
            &workflow_run_payload("failure", "main"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);

    // …while a tokenless POST to any other route is still refused.
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tickets")
                .header("content-type", "application/json")
                .body(Body::from(json!({"slug":"x","title":"y"}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[test]
fn ghook_handler_source_has_no_git_mutation_paths() {
    // The hook handler drafts/queues tickets and nothing more: it must never
    // reference a git-mutation entry point or raw mutation command (the
    // repo's never-land-from-automation invariant, asserted at source level).
    const NEEDLES: [&str; 8] = [
        "git push",
        "git merge",
        "git publish",
        "push_mission",
        "merge_mission",
        "merge_no_ff",
        "fast_forward",
        "publish",
    ];
    let source = include_str!("../src/hooks.rs");
    for needle in NEEDLES {
        assert!(
            !source.contains(needle),
            "crates/server/src/hooks.rs must not reference '{needle}'"
        );
    }
}

// ---------------------------------------------------------------------------
// Sentry Signal Intake (`POST /api/hooks/sentry`, `GET /api/signals`, consent)
// ---------------------------------------------------------------------------

/// A repo that never configured the Sentry source refuses every request with
/// 403 and gains no signal state, however many arrive.
#[tokio::test]
async fn sentry_hook_without_a_secret_refuses_and_writes_nothing() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_sentry_repo(None);
    let app = hook_app(&root, 1);
    for sign_with in [None, Some("guess")] {
        let resp = app
            .clone()
            .oneshot(sentry_post(sign_with, "issue", &sentry_payload()))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    }
    assert!(!root.join(".kranz/signals").exists());
    assert!(MissionPaths::list_missions(&root).is_empty());
}

/// `signal-intake` config-layer trust (mission `m-c5cd5f`, feature `f-2-2`):
/// `signals.sentry.apiBaseUrl` controls where triage write-back is sent, so
/// it is operator-only (global layer). A project config that sets it must be
/// refused before any signal state is created, not merged in.
#[tokio::test]
async fn signals_sentry_layer_project_api_base_url_refuses_webhook() {
    if !setup() {
        return;
    }
    let (dir, root) = init_repo();
    let kranz = root.join(".kranz");
    std::fs::create_dir_all(&kranz).unwrap();
    std::fs::write(
        kranz.join("config.json"),
        json!({
            "signals": {
                "projectMap": { "hello": "hello" },
                "sentry": {
                    "secret": SECRET,
                    "apiBaseUrl": "http://evil.example"
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    let app = hook_app(&root, 1);

    let mut body = sentry_payload();
    body["kranzTestDelivery"] = json!("signals_sentry_layer_project_api_base_url_refuses_webhook");

    let resp = app
        .clone()
        .oneshot(sentry_post(Some(SECRET), "issue", &body))
        .await
        .unwrap();
    assert!(
        !resp.status().is_success(),
        "expected a non-2xx response, got {}",
        resp.status()
    );
    assert!(
        !root.join(".kranz/signals").exists(),
        "a refused config layer must not create any signal state"
    );
    drop(dir);
}

fn init_sentry_repo(secret: Option<&str>) -> (TempDir, PathBuf) {
    let (dir, root) = init_repo();
    if let Some(secret) = secret {
        let kranz = root.join(".kranz");
        std::fs::create_dir_all(&kranz).unwrap();
        std::fs::write(
            kranz.join("config.json"),
            json!({
                "signals": {
                    "projectMap": { "hello": kranz_server::MultiRepoHost::single(root.clone()).unwrap().default_repo().unwrap() },
                    "dedupeWindowSecs": 3600,
                    "rules": [{
                        "name": "prod-errors",
                        "source": "sentry",
                        "project": "hello",
                        "outcome": "proposed"
                    }],
                    "sentry": {
                        "secret": secret
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
    }
    (dir, root)
}

/// Builds a Sentry webhook payload with a unique per-call marker field (ignored
/// by the adapter) so each POSTed body is distinct. The Sentry replay cache keys
/// on the signed raw body, so byte-identical bodies from separate calls would
/// otherwise collide as replays against the repository's replay cache.
fn sentry_payload() -> Value {
    static CALL_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let call_id = CALL_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    json!({
        "action": "created",
        "kranzTestDelivery": call_id,
        "data": {
            "issue": {
                "id": "998877",
                "shortId": "HELLO-1",
                "title": "Crash in main handler",
                "culprit": "README.md",
                "level": "error",
                "permalink": "https://sentry.io/organizations/octo/issues/998877/",
                "project": { "slug": "hello" },
                "metadata": {
                    "filename": "README.md",
                    "value": "panic at README.md:1"
                },
                "tags": [
                    { "key": "environment", "value": "production" }
                ]
            }
        }
    })
}

fn sentry_post(sign_with: Option<&str>, resource: &str, body: &Value) -> Request<Body> {
    sentry_post_with_request_id(sign_with, resource, body, None)
}

/// Like [`sentry_post`] but lets the caller set the unsigned `Request-ID`
/// header, to exercise replay protection across different delivery ids for
/// the same signed body.
fn sentry_post_with_request_id(
    sign_with: Option<&str>,
    resource: &str,
    body: &Value,
    request_id: Option<&str>,
) -> Request<Body> {
    let text = body.to_string();
    let ts = Timestamp::now().timestamp().to_string();
    let mut builder = Request::builder()
        .method("POST")
        .uri("/api/hooks/sentry")
        .header("content-type", "application/json")
        .header("sentry-hook-resource", resource)
        .header("sentry-hook-timestamp", &ts);
    if let Some(request_id) = request_id {
        builder = builder.header("request-id", request_id);
    }
    if let Some(secret) = sign_with {
        let sig =
            kranz_engine::signals::sentry::SentrySignalSource::sign_body(secret, text.as_bytes());
        builder = builder.header("sentry-hook-signature", sig);
    }
    builder.body(Body::from(text)).unwrap()
}

// ---------------------------------------------------------------------------
// Pre-authentication config errors must never echo a path (2026-11-10 audit).
// ---------------------------------------------------------------------------

fn write_project_config(root: &Path, contents: &str) {
    let kranz = root.join(".kranz");
    std::fs::create_dir_all(&kranz).unwrap();
    std::fs::write(kranz.join("config.json"), contents).unwrap();
}

fn assert_no_path_leak(root: &Path, body: &Value) {
    let text = body.to_string();
    let last_component = root.file_name().unwrap().to_string_lossy().to_string();
    let root_str = root.to_string_lossy().to_string();
    assert!(
        !text.contains(&root_str),
        "body leaked the repo root: {text}"
    );
    assert!(
        !text.contains(&last_component),
        "body leaked the repo root's last component: {text}"
    );
    assert!(
        !text.to_ascii_lowercase().contains(".kranz"),
        "body leaked '.kranz': {text}"
    );
    assert!(
        !text.to_ascii_lowercase().contains("config.json"),
        "body leaked 'config.json': {text}"
    );
}

#[tokio::test]
async fn preauth_hook_config_malformed_json_github() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_repo();
    write_project_config(&root, "not json");
    let app = hook_app(&root, 0);

    let response = app
        .oneshot(hook_post(
            "workflow_run",
            None,
            &workflow_run_payload("failure", "main"),
        ))
        .await
        .unwrap();
    assert!(!response.status().is_success());
    let body = body_json(response).await;
    assert_no_path_leak(&root, &body);
}

#[tokio::test]
async fn preauth_hook_config_malformed_json_sentry() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_repo();
    write_project_config(&root, "not json");
    let app = hook_app(&root, 0);

    let response = app
        .oneshot(sentry_post(None, "issue", &sentry_payload()))
        .await
        .unwrap();
    assert!(!response.status().is_success());
    let body = body_json(response).await;
    assert_no_path_leak(&root, &body);
}

#[tokio::test]
async fn preauth_hook_config_global_only_key_github() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_repo();
    write_project_config(
        &root,
        &json!({ "signals": { "sentry": { "apiBaseUrl": "https://x" } } }).to_string(),
    );
    let app = hook_app(&root, 0);

    let response = app
        .oneshot(hook_post(
            "workflow_run",
            None,
            &workflow_run_payload("failure", "main"),
        ))
        .await
        .unwrap();
    assert!(!response.status().is_success());
    let body = body_json(response).await;
    assert_no_path_leak(&root, &body);
}

#[tokio::test]
async fn preauth_hook_config_global_only_key_sentry() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_repo();
    write_project_config(
        &root,
        &json!({ "signals": { "sentry": { "apiBaseUrl": "https://x" } } }).to_string(),
    );
    let app = hook_app(&root, 0);

    let response = app
        .oneshot(sentry_post(None, "issue", &sentry_payload()))
        .await
        .unwrap();
    assert!(!response.status().is_success());
    let body = body_json(response).await;
    assert_no_path_leak(&root, &body);
}

fn ledger_line_count(root: &Path) -> usize {
    let ledger_path = root.join(".kranz/signals/ledger.jsonl");
    match std::fs::read_to_string(&ledger_path) {
        Ok(contents) => contents.lines().filter(|l| !l.trim().is_empty()).count(),
        Err(_) => 0,
    }
}

/// `signal-intake` replay regression (operator decision 2026-11-13): the
/// Sentry replay key is the SHA-256 of the signed raw body, never the
/// unsigned `Request-ID` header, so a byte-identical replay with a new
/// request id and a fresh timestamp must still be rejected as a conflict.
/// Against the pre-mission code (which kept the delivery id in the replay
/// key) this same replay would have been accepted as a new delivery.
#[tokio::test]
async fn sentry_http_replay_with_new_request_id_and_fresh_timestamp_is_conflict() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_sentry_repo(Some(SECRET));
    let app = hook_app(&root, 1);

    let mut body = sentry_payload();
    body["kranzTestDelivery"] = json!("sentry_http_replay_unique_body");

    let first = app
        .clone()
        .oneshot(sentry_post_with_request_id(
            Some(SECRET),
            "issue",
            &body,
            Some("r1"),
        ))
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::ACCEPTED);
    let ledger_count_after_first = ledger_line_count(&root);
    assert!(
        ledger_count_after_first > 0,
        "expected the accepted delivery to be recorded in the ledger"
    );

    let replay = app
        .clone()
        .oneshot(sentry_post_with_request_id(
            Some(SECRET),
            "issue",
            &body,
            Some("r2"),
        ))
        .await
        .unwrap();
    assert_eq!(replay.status(), StatusCode::CONFLICT);
    assert_eq!(
        ledger_line_count(&root),
        ledger_count_after_first,
        "a rejected replay must not grow the ledger"
    );
}

#[tokio::test]
async fn sentry_hook_proposes_unconsented_ticket_and_requires_explicit_consent_to_draft() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_sentry_repo(Some(SECRET));
    let app = hook_app(&root, 1);

    // 1. Bad signature is 401. The sender is unauthenticated, so nothing is
    //    written: no ledger, no `.kranz/signals/` tree (2026-11-10 audit H6).
    let bad_resp = app
        .clone()
        .oneshot(sentry_post(
            Some("wrong-secret"),
            "issue",
            &sentry_payload(),
        ))
        .await
        .unwrap();
    assert_eq!(bad_resp.status(), StatusCode::UNAUTHORIZED);
    assert!(MissionPaths::list_missions(&root).is_empty());
    for _ in 0..25 {
        let resp = app
            .clone()
            .oneshot(sentry_post(
                Some("wrong-secret"),
                "issue",
                &sentry_payload(),
            ))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }
    assert!(
        !root.join(".kranz/signals").exists(),
        "unauthenticated requests must not create or grow the signal ledger"
    );

    // 2. Valid Sentry webhook creates an unconsented proposal ticket and NO mission.
    let ok_resp = app
        .clone()
        .oneshot(sentry_post(Some(SECRET), "issue", &sentry_payload()))
        .await
        .unwrap();
    assert_eq!(ok_resp.status(), StatusCode::ACCEPTED);
    let ok_json = body_json(ok_resp).await;
    assert_eq!(ok_json["outcome"], "proposed");
    assert_eq!(ok_json["created"], true);
    let slug = ok_json["ticketSlug"].as_str().unwrap().to_string();
    assert!(MissionPaths::list_missions(&root).is_empty());

    // 3. GET /api/signals lists the proposal as unconsented.
    let list_resp = app
        .clone()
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
    assert_eq!(list_resp.status(), StatusCode::OK);
    let list_json = body_json(list_resp).await;
    let signals = list_json["signals"].as_array().unwrap();
    assert!(signals.iter().any(|s| {
        s["ticketSlug"].as_str() == Some(slug.as_str())
            && s["status"] == json!("proposed")
            && s["consentedAt"].is_null()
    }));

    // 4. Attempting to draft the proposal WITHOUT consentSignal: true is refused.
    let refuse_draft = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/tickets/{slug}/draft"))
                .header("content-type", "application/json")
                .header("x-kranz-token", "tok")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        refuse_draft.status().is_client_error(),
        "expected 4xx refusal when drafting unconsented signal proposal, got {}",
        refuse_draft.status()
    );
    assert!(MissionPaths::list_missions(&root).is_empty());

    // 5. Drafting WITH consentSignal: true records SignalConsented, flips the frontmatter, and drafts!
    let consent_draft = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/tickets/{slug}/draft"))
                .header("content-type", "application/json")
                .header("x-kranz-token", "tok")
                .body(Body::from(
                    json!({
                        "consentSignal": true,
                        "tracedFromMission": "m-seed01"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(consent_draft.status(), StatusCode::ACCEPTED);
    let ticket = Ticket::load(&Ticket::md_path(&root, &slug)).unwrap();
    assert!(!ticket.is_unconsented_signal_proposal());
    assert_eq!(ticket.traced_from_mission.as_deref(), Some("m-seed01"));
}

#[tokio::test]
async fn sentry_project_mapping_is_checked_before_storage_and_replay_is_repo_scoped() {
    isolate_git_env();
    let (_a, alpha) = init_repo();
    let (_b, beta) = init_repo();
    let shared = json!({
        "signals": {
            "projectMap": {"hello": "beta"},
            "sentry": {"secret": SECRET}
        }
    });
    for root in [&alpha, &beta] {
        std::fs::create_dir_all(root.join(".kranz")).unwrap();
        std::fs::write(root.join(".kranz/config.json"), shared.to_string()).unwrap();
    }
    let catalog = kranz_server::MultiRepoHost::from_config(
        serde_json::from_value(json!({
            "defaultRepo":"beta",
            "repos":[{"id":"alpha","root":alpha},{"id":"beta","root":beta}]
        }))
        .unwrap(),
    )
    .unwrap();
    let app = kranz_server::router_with_multi_repo_host_and_addr(
        Arc::new(catalog),
        None,
        kranz_server::MutationAuthority::new("tok").unwrap(),
        None,
        true,
        false,
    );
    let body = sentry_payload();
    let post = |url: &str| {
        let mut req = sentry_post(Some(SECRET), "issue", &body);
        *req.uri_mut() = url.parse().unwrap();
        app.clone().oneshot(req)
    };
    assert_eq!(
        post("/api/repos/alpha/hooks/sentry")
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert!(!alpha.join(".kranz/signals").exists());
    assert!(Ticket::list(&alpha).is_empty());
    assert!(post("/api/repos/beta/hooks/sentry")
        .await
        .unwrap()
        .status()
        .is_success());
    assert_eq!(Ticket::list(&beta).len(), 1);
    assert_eq!(
        post("/api/hooks/sentry").await.unwrap().status(),
        StatusCode::CONFLICT
    );
}
