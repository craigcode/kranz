//! `MissionHost::draft` (roadmap f-1-2): drafting a backlog ticket
//! end-to-end through the host, driven entirely by the engine's mock backend
//! — no real `claude` binary. Mirrors the mock-wiring conventions of
//! `crates/engine/tests/draft_test.rs` and the git-isolation discipline of
//! `crates/server/tests/host_test.rs`.

use kranz_engine::backend::AgentBackend;
use kranz_engine::backend_mock::{mock_init, mock_result_text, mock_text, MockBackend, MockScript};
use kranz_engine::ticket::{Ticket, TicketState};
use kranz_server::MissionHost;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Once};
use tempfile::TempDir;

// ---------------------------------------------------------------------------
// Git fixtures (same isolation discipline as host_test.rs / draft_test.rs)
// ---------------------------------------------------------------------------

static ENV_ISOLATION: Once = Once::new();

fn isolate_git_env() {
    ENV_ISOLATION.call_once(|| {
        let missing = std::env::temp_dir().join(format!(
            "kranz-tickets-host-test-no-config-{}",
            std::process::id()
        ));
        std::env::set_var("GIT_CONFIG_GLOBAL", &missing);
        std::env::set_var("GIT_CONFIG_SYSTEM", &missing);
        if let Ok(ceiling) = std::fs::canonicalize(std::env::temp_dir()) {
            std::env::set_var("GIT_CEILING_DIRECTORIES", ceiling);
        }
        let home = std::env::temp_dir().join(format!(
            "kranz-tickets-host-test-home-{}",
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
    (dir, root)
}

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// The orchestrator streaming script: session-start seed turn ("ready"), then
/// one entry of `replies` per subsequent engine turn (planning_turn, then
/// request_plan).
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

fn write_ticket(repo: &Path, slug: &str, body: &str) {
    let dir = Ticket::tickets_dir(repo);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{slug}.md"));
    std::fs::write(&path, body).unwrap();
}

const TICKET_BODY: &str = "\
---
title: Rate limit
priority: 2
---

## Goal
Add rate limiting.
";

// ---------------------------------------------------------------------------
// draft() end-to-end
// ---------------------------------------------------------------------------

#[tokio::test]
async fn draft_parks_ticket_for_review_with_mission_recorded() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_repo();
    write_ticket(&root, "rl", TICKET_BODY);

    // The goal seeded to the orchestrator folds the ticket's Goal section —
    // matches `Ticket::mission_goal()` for a ticket with no scoping answers,
    // acceptance hints, or context.
    let goal = "Add rate limiting.";
    let backend: Arc<dyn AgentBackend> =
        Arc::new(MockBackend::with_scripts(vec![orch_script(vec![
            "seeded, thinking...".to_string(),
            plan_json(goal),
        ])]));
    let host = MissionHost::with_backend(root.clone(), backend);

    let outcome = host.draft("rl", false).await.expect("draft must succeed");

    let mission_id = match &outcome {
        kranz_engine::draft::DraftOutcome::ParkedForReview {
            mission_id,
            mission_branch,
        } => {
            assert_eq!(mission_branch, &format!("kranz/mission-{mission_id}"));
            mission_id.clone()
        }
        other => panic!("expected ParkedForReview, got {other:?}"),
    };

    assert_eq!(Ticket::read_state(&root, "rl"), TicketState::Review);
    assert_eq!(
        Ticket::mission_for(&root, "rl").as_deref(),
        Some(mission_id.as_str())
    );

    // The mission the draft created is observable/resumable afterward: its
    // engine was released back out of the registry (an idempotent `release`
    // returns `true` for a mission already free), and its event log exists
    // on disk for a WS tail to observe.
    assert!(host.release(&mission_id).expect("release must not error"));
    assert!(kranz_engine::paths::MissionPaths::new(&root, &mission_id)
        .events_file()
        .is_file());
}

#[tokio::test]
async fn direct_start_and_resume_refuse_a_parked_signal_without_its_receipt() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_repo();
    write_ticket(&root, "rl", TICKET_BODY);
    let backend = Arc::new(MockBackend::with_scripts(vec![orch_script(vec![
        "seeded".to_string(),
        plan_json("Add rate limiting."),
    ])]));
    let host = MissionHost::with_backend(root.clone(), backend.clone());
    host.draft("rl", false).await.unwrap();
    let id = Ticket::mission_for(&root, "rl").unwrap();
    let before = backend.started_specs().len();
    // A legacy plan with only the projection was parked by the queue drain.
    write_ticket(
        &root,
        "rl",
        "---\nsignal: sig-rate\nsignal-proposal: consented\n---\n## Goal\nAdd rate limiting.\n",
    );
    Ticket::write_state(&root, "rl", TicketState::Parked, None).unwrap();
    // Even a second, ordinary link sorted before the signal cannot hide it.
    write_ticket(&root, "another", TICKET_BODY);
    Ticket::record_mission(&root, "another", &id).unwrap();
    let err = host.start(&id).await.unwrap_err();
    assert_eq!(err.status, axum::http::StatusCode::CONFLICT);
    assert!(err.message.contains("no verified consent receipt"));

    // The direct CLI run path resumes and drives the engine without a host.
    let mut engine = kranz_engine::orchestrator::MissionEngine::resume(
        backend.clone(),
        root.clone(),
        &id,
        kranz_engine::event_log::LockForce::No,
    )
    .unwrap();
    let err = engine.run().await.unwrap_err();
    assert!(
        err.to_string().contains("no verified consent receipt"),
        "{err}"
    );
    assert_eq!(backend.started_specs().len(), before);
    assert_eq!(Ticket::read_state(&root, "rl"), TicketState::Parked);
    kranz_engine::signals::proposal::consent_signal_proposal(&root, "rl", "operator", None, None)
        .unwrap();
    Ticket::ensure_mission_signal_consent(&root, &id)
        .await
        .unwrap();
}

#[tokio::test]
async fn approved_signal_mission_retains_its_receipt_requirement_after_relinking() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_repo();
    write_ticket(
        &root,
        "rl",
        "---\nsignal: sig-rate\nsignal-proposal: unconsented\n---\n## Goal\nAdd rate limiting.\n",
    );
    kranz_engine::signals::proposal::consent_signal_proposal(&root, "rl", "operator", None, None)
        .unwrap();
    let backend = Arc::new(MockBackend::with_scripts(vec![orch_script(vec![
        "seeded".to_string(),
        plan_json("Add rate limiting."),
    ])]));
    let host = MissionHost::with_backend(root.clone(), backend.clone());
    host.draft("rl", false).await.unwrap();
    let id = Ticket::mission_for(&root, "rl").unwrap();
    Ticket::record_mission(&root, "rl", "m-replacement").unwrap();
    Ticket::ensure_mission_signal_consent(&root, &id)
        .await
        .unwrap();
    let ledger = root.join(".kranz/signals/ledger.jsonl");
    let before = backend.started_specs().len();
    std::fs::write(ledger, b"unverifiable\n").unwrap();
    assert!(host.start(&id).await.is_err());
    assert_eq!(backend.started_specs().len(), before);
}

#[tokio::test]
async fn draft_rejects_an_invalid_slug_as_bad_request() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_repo();
    let backend: Arc<dyn AgentBackend> = Arc::new(MockBackend::new());
    let host = MissionHost::with_backend(root, backend);

    let err = host
        .draft("../escape", false)
        .await
        .expect_err("must reject traversal slug");
    assert_eq!(err.status, axum::http::StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn draft_of_a_missing_ticket_is_not_found() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_repo();
    let backend: Arc<dyn AgentBackend> = Arc::new(MockBackend::new());
    let host = MissionHost::with_backend(root, backend);

    let err = host
        .draft("does-not-exist", false)
        .await
        .expect_err("must 404");
    assert_eq!(err.status, axum::http::StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn hosted_drafts_validate_notes_lifecycle_and_signal_receipt_before_launch() {
    if !setup() {
        return;
    }
    let (_dir, root) = init_repo();
    let mock = Arc::new(MockBackend::new());
    let host = MissionHost::with_backend(root.clone(), mock.clone());
    write_ticket(&root, "sample", TICKET_BODY);
    let notes = Ticket::tickets_dir(&root).join("sample.notes.jsonl");
    std::fs::write(&notes, "broken\n").unwrap();
    Ticket::write_state(&root, "sample", TicketState::Review, Some("prior".into())).unwrap();
    Ticket::record_mission(&root, "sample", "m-prior").unwrap();
    assert!(host.draft_async("sample", false).await.is_err());
    assert!(host.draft("sample", false).await.is_err());
    assert_eq!(Ticket::read_state(&root, "sample"), TicketState::Review);
    assert_eq!(
        Ticket::mission_for(&root, "sample").as_deref(),
        Some("m-prior")
    );
    std::fs::remove_file(notes).unwrap();

    for state in [TicketState::Queued, TicketState::Running, TicketState::Done] {
        Ticket::write_state(&root, "sample", state, None).unwrap();
        assert_eq!(
            host.draft("sample", false).await.unwrap_err().status,
            axum::http::StatusCode::CONFLICT
        );
        assert_eq!(Ticket::read_state(&root, "sample"), state);
    }
    write_ticket(&root, "signal", "---\nsignal: sig-sample\nsignal-proposal: consented\n---\n# Sample\n\n## Goal\nFix sample\n");
    assert_eq!(
        host.draft("signal", false).await.unwrap_err().status,
        axum::http::StatusCode::CONFLICT
    );
    assert!(kranz_engine::paths::MissionPaths::list_missions(&root).is_empty());
    assert!(mock.started_specs().is_empty());
}

#[test]
fn dropping_failed_draft_restores_only_its_own_ticket_reservation() {
    let root = TempDir::new().unwrap();
    let repo = root.path();
    write_ticket(repo, "retry", TICKET_BODY);
    Ticket::write_state(repo, "retry", TicketState::Review, Some("prior".into())).unwrap();
    Ticket::record_mission(repo, "retry", "m-prior").unwrap();
    let status = Ticket::tickets_dir(repo).join("retry.status");
    let original = std::fs::read(&status).unwrap();
    let start = || {
        Ticket::load(&Ticket::md_path(repo, "retry"))
            .unwrap()
            .reserve_draft(repo, "m-failed")
            .unwrap()
    };
    drop(start());
    assert_eq!(std::fs::read(&status).unwrap(), original);
    let pending = start();
    Ticket::record_mission(repo, "retry", "m-replacement").unwrap();
    drop(pending);
    assert_eq!(
        Ticket::mission_for(repo, "retry").as_deref(),
        Some("m-replacement")
    );
    assert_eq!(Ticket::read_state(repo, "retry"), TicketState::Drafting);
}
