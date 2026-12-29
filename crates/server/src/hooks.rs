//! `POST /api/hooks/github` — the GitHub webhook trigger endpoint (design
//! D-F, ticket `trigger-ci-pr-fix-mission`).
//!
//! The route authenticates with the per-repo `hooks.secret` HMAC
//! (`X-Hub-Signature-256`), NOT the mutation token — the token gate exempts
//! this path, and with no secret configured the route refuses ALL requests
//! closed. Accepted events draft ONE deduped ticket through the normal
//! pipeline (the [`kranz_engine::hooks`] core decides); the route's only
//! action set is draft / draft+queue, and a regression test scans this file
//! to keep it free of any git-mutation path. Every decision — accepted,
//! ignored, refused — emits one structured log line (never the secret, the
//! signature, or the raw body).

use crate::error::ApiError;
use crate::ServerState;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use kranz_engine::error::EngineError;
use kranz_engine::git_ops::GitRepo;
use kranz_engine::hooks::{self, HooksConfig, Trigger, TriggerDraft};
use kranz_engine::signals::proposal::{ingest_verified_signal_for_repo, IngestResult};
use kranz_engine::signals::sentry::SentrySignalSource;
use kranz_engine::signals::source::DropReason;
use kranz_engine::signals::triage::SignalsConfig;
use kranz_engine::timestamp::Timestamp;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// `POST /api/hooks/github` — see module docs. Always answers a JSON body;
/// refusals are honest status codes (401 bad signature, 403 wrong repo or
/// unconfigured, 400/422 malformed), non-trigger events are 202-ignored.
pub(crate) async fn github_hook(
    axum::Extension(context): axum::Extension<Arc<crate::RepoContext>>,
    State(server): State<Arc<ServerState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let repo_root = server.host.repo_root().clone();
    let event = context
        .github_work
        .run(move || verify_github(&repo_root, &headers, &body))
        .await?;
    match event {
        GithubEvent::Ignored(reason) => Ok((
            StatusCode::ACCEPTED,
            Json(json!({"outcome": "ignored", "reason": reason})),
        )),
        GithubEvent::Matched(verified) => {
            // Reject saturation before writing a deduplication ticket. Once
            // admitted, reservation and launch survive a client disconnect.
            let (trigger, cfg) = *verified;
            server
                .host
                .blocking(move |host| draft_github(host, trigger, cfg))
                .await
        }
    }
}

enum GithubEvent {
    Ignored(&'static str),
    Matched(Box<(Trigger, HooksConfig)>),
}

fn verify_github(
    repo_root: &Path,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<GithubEvent, ApiError> {
    let event = headers
        .get("x-github-event")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();

    // An unsigned caller must never see paths in a config-load error.
    let mut cfg = hooks::load_hooks(repo_root).map_err(|error| hook_config_error(&error))?;

    // Absent secret ⇒ refuse closed, never open-accept.
    let Some(secret) = cfg.secret.take().filter(|s| !s.is_empty()) else {
        decision(
            &event,
            None,
            None,
            "refused",
            "no hooks.secret configured; route closed",
        );
        return Err(ApiError::forbidden(
            "github hooks are not configured for this repository (no hooks.secret)",
        ));
    };

    let signature = headers
        .get("x-hub-signature-256")
        .and_then(|value| value.to_str().ok());
    if !hooks::verify_signature(&secret, body, signature) {
        decision(&event, None, None, "refused", "bad X-Hub-Signature-256");
        return Err(ApiError::unauthorized("invalid X-Hub-Signature-256"));
    }

    // Allowlisted event kinds only; everything else is 202-ignored.
    if !hooks::ACCEPTED_EVENTS.contains(&event.as_str()) {
        decision(&event, None, None, "ignored", "event kind not allowlisted");
        return Ok(GithubEvent::Ignored("event kind not allowlisted"));
    }

    let payload = Value::Object(crate::request_json::parse_json_object(body).inspect_err(
        |_| {
            decision(&event, None, None, "refused", "invalid webhook JSON object");
        },
    )?);

    // No cross-repo triggers: the payload's repository.full_name must match
    // the served repo's origin identity. Opening the repo and reading its
    // remote shells out to git, which is blocking work.
    let served = served_full_name(repo_root)?.ok_or_else(|| {
        ApiError::forbidden(
            "cannot establish the served repository's GitHub full_name (origin remote \
                 missing or not a github.com URL); refusing webhooks closed",
        )
    })?;
    match hooks::repo_full_name_from_payload(&payload) {
        Some(claimed) if claimed.eq_ignore_ascii_case(&served) => {}
        _ => {
            decision(
                &event,
                None,
                None,
                "refused",
                "payload repository does not match served repository",
            );
            return Err(ApiError::forbidden(
                "webhook repository does not match the served repository",
            ));
        }
    }

    // The event still has to match a trigger rule (action, conclusion,
    // branch, label); anything else is 202-ignored.
    let Some(trigger) = hooks::parse_trigger(&event, &payload, &cfg) else {
        decision(&event, None, None, "ignored", "no trigger rule matched");
        return Ok(GithubEvent::Ignored("event did not match a trigger rule"));
    };

    Ok(GithubEvent::Matched(Box::new((trigger, cfg))))
}

fn draft_github(
    host: &crate::MissionHost,
    trigger: Trigger,
    cfg: HooksConfig,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let draft_outcome = hooks::reserve_trigger_ticket(host.repo_root(), &trigger, &cfg)?;
    let Some(draft_outcome) = draft_outcome else {
        decision_trigger(
            &trigger,
            "rate-limited",
            "hooks.ciDraftsPerHour reached for CI-failure drafts",
        );
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "outcome": "rate-limited",
                "reason": format!(
                    "at most {} CI-failure tickets are drafted per hour (hooks.ciDraftsPerHour)",
                    cfg.ci_drafts_per_hour
                ),
            })),
        ));
    };

    match draft_outcome {
        TriggerDraft::Duplicate { slug } => {
            decision_trigger(
                &trigger,
                "duplicate",
                "a ticket already exists for this trigger",
            );
            Ok((
                StatusCode::ACCEPTED,
                Json(json!({ "outcome": "duplicate", "ticketSlug": slug })),
            ))
        }
        TriggerDraft::Drafted { slug } => {
            // The existing draft pipeline. With `hooks.autoQueue` on and the
            // queue label present the drafted plan is queued with no local
            // review; otherwise it parks for review. Nothing starts running
            // here: a queued mission still waits for `kranz work`.
            let then_enqueue = trigger.consent.then_enqueue();
            let claim = host.claim_draft(&slug)?;
            let (mission_id, _task) = host.reserve_and_spawn_draft(
                &slug,
                kranz_engine::draft::DraftOrigin::Github(trigger.consent),
                claim,
            )?;
            decision_trigger(
                &trigger,
                "accepted",
                "ticket drafted through the normal pipeline",
            );
            Ok((
                StatusCode::ACCEPTED,
                Json(json!({
                    "outcome": "drafted",
                    "ticketSlug": slug,
                    "missionId": mission_id,
                    "queued": then_enqueue,
                })),
            ))
        }
    }
}

/// Authentication and parsing have their own pool. Unauthenticated GitHub
/// traffic cannot occupy lifecycle, Sentry or ordinary read slots.
pub(crate) const MAX_GITHUB_WORK: usize = 4;

/// Separate per-repository budget shared by scoped and unscoped Sentry URLs.
/// A slow intake must leave capacity for ordinary reads and operator actions.
pub(crate) const MAX_SENTRY_WORK: usize = 4;

/// A webhook config-load failure never reaches the client with the engine's
/// path-bearing message; the client gets a fixed, path-free body and the
/// operator gets the real error on stderr.
fn hook_config_error(error: &EngineError) -> ApiError {
    eprintln!("kranz serve: hook configuration error: {error}");
    ApiError::bad_request("hook configuration is invalid; see the kranz serve log")
}

/// The served repository's `owner/repo`, derived from its `origin` remote.
/// `Ok(None)` when there is no origin or it is not a github.com URL — the
/// caller refuses closed.
fn served_full_name(repo_root: &Path) -> Result<Option<String>, ApiError> {
    let repo = GitRepo::open(repo_root)?;
    let url = repo.remote_url("origin")?;
    Ok(url.as_deref().and_then(hooks::github_full_name_from_remote))
}

/// One structured decision line per webhook: source event, actor, consent
/// state, outcome, and a short detail. NEVER the secret, the signature, or
/// the raw body.
fn decision(event: &str, actor: Option<&str>, consent: Option<&str>, outcome: &str, detail: &str) {
    tracing::info!(
        target: "kranz::hooks",
        event = event,
        actor = actor.unwrap_or("-"),
        consent = consent.unwrap_or("-"),
        outcome = outcome,
        detail = detail,
        "github hook decision"
    );
}

/// [`decision`] for a parsed trigger: actor and consent come from the
/// (already bounded/scrubbed) trigger itself.
fn decision_trigger(trigger: &Trigger, outcome: &str, detail: &str) {
    let event = match trigger.kind {
        hooks::TriggerKind::CiFailure => "workflow_run",
        hooks::TriggerKind::PrComment => "pr-comment",
    };
    decision(
        event,
        Some(&trigger.actor),
        Some(trigger.consent.as_str()),
        outcome,
        detail,
    );
}

/// `POST /api/hooks/sentry` — the Sentry issue/alert webhook endpoint
/// (`docs/scoping/signal-intake.md`, `signal-intake-7-first-source`).
///
/// Authenticates via `Sentry-Hook-Signature` (HMAC-SHA256) +
/// `Sentry-Hook-Timestamp` (5-minute skew window, a freshness check only) +
/// a bounded replay cache keyed on the SHA-256 of the signed raw body, which
/// remembers an accepted delivery for at least 24 hours on the server clock.
/// Never drafts, queues, or executes a mission automatically; produces at most
/// an undrafted proposal ticket with `signal-proposal: unconsented`.
pub(crate) async fn sentry_hook(
    axum::Extension(context): axum::Extension<Arc<crate::RepoContext>>,
    State(server): State<Arc<ServerState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let repo_root = server.host.repo_root().clone();
    // Acquire capacity before config I/O, and keep it in the blocking task
    // even when the HTTP client disconnects. Only check/insert holds the
    // shared replay cache mutex. Verified writes serialize independently.
    let result = context
        .sentry_work
        .clone()
        .run(move || {
            let signals_cfg = SignalsConfig::load(&repo_root).map_err(|e| hook_config_error(&e))?;
            let sentry_cfg = signals_cfg.sentry.clone().unwrap_or_default();
            if sentry_cfg
                .secret
                .as_deref()
                .is_none_or(|secret| secret.trim().is_empty())
            {
                return Err(ApiError::forbidden(
                "sentry hooks are not configured for this repository (no signals.sentry.secret)",
            ));
            }
            let source = SentrySignalSource::new(sentry_cfg);
            let mut header_map = BTreeMap::new();
            for (name, value) in &headers {
                if let Ok(v) = value.to_str() {
                    header_map.insert(name.as_str().to_ascii_lowercase(), v.to_string());
                }
            }
            ingest_verified_signal_for_repo(
                context.id(),
                &repo_root,
                &source,
                &header_map,
                &body,
                &signals_cfg,
                Timestamp::now(),
                &mut context.sentry_replay.clone(),
            )
            .map_err(ApiError::from)
        })
        .await?;

    match result {
        IngestResult::Dropped { reason } => {
            tracing::info!(
                target: "kranz::hooks",
                source = "sentry",
                reason = reason.as_str(),
                "sentry hook dropped"
            );
            match reason {
                DropReason::SecretNotConfigured => Err(ApiError::forbidden(
                    "sentry hooks are not configured for this repository (no signals.sentry.secret)",
                )),
                DropReason::MissingSignature
                | DropReason::InvalidSignature
                | DropReason::MissingTimestamp
                | DropReason::InvalidTimestamp
                | DropReason::TimestampSkew => Err(ApiError::unauthorized(reason.as_str())),
                DropReason::RepositoryMismatch => Err(ApiError::forbidden(reason.as_str())),
                DropReason::ReplayedDelivery => Err(ApiError::conflict(reason.as_str())),
                DropReason::BodyTooLarge | DropReason::MalformedPayload => {
                    Err(ApiError::bad_request(reason.as_str()))
                }
                DropReason::UnsupportedEvent => Ok((
                    StatusCode::ACCEPTED,
                    Json(json!({ "outcome": "ignored", "reason": reason.as_str() })),
                )),
            }
        }
        IngestResult::Parked {
            signal_id,
            rule,
            dedupe_count,
        } => Ok((
            StatusCode::ACCEPTED,
            Json(json!({
                "outcome": "parked",
                "signalId": signal_id,
                "rule": rule,
                "dedupeCount": dedupe_count,
            })),
        )),
        IngestResult::NotACodeChange {
            signal_id,
            rule,
            dedupe_count,
        } => Ok((
            StatusCode::ACCEPTED,
            Json(json!({
                "outcome": "not_a_code_change",
                "signalId": signal_id,
                "rule": rule,
                "dedupeCount": dedupe_count,
            })),
        )),
        IngestResult::Proposed(proposal) => Ok((
            StatusCode::ACCEPTED,
            Json(json!({
                "outcome": "proposed",
                "signalId": proposal.signal_id,
                "ticketSlug": proposal.ticket_slug,
                "created": proposal.created,
                "dedupeCount": proposal.dedupe_count,
                "candidateMissions": proposal.candidate_missions,
            })),
        )),
    }
}

#[cfg(test)]
#[tokio::test]
async fn sentry_aliases_share_a_bounded_pool_separate_from_reads() {
    check_hook_aliases("sentry", MAX_SENTRY_WORK, |context| {
        context.sentry_work.clone()
    })
    .await;
}

#[tokio::test]
async fn github_aliases_share_a_bounded_pool_separate_from_reads() {
    check_hook_aliases("github", MAX_GITHUB_WORK, |context| {
        context.github_work.clone()
    })
    .await;
}

#[cfg(test)]
async fn check_hook_aliases(
    name: &str,
    limit: usize,
    pool: fn(&crate::RepoContext) -> crate::read_work::ReadWork,
) {
    use axum::body::Body;
    use axum::http::Request;
    use std::time::Duration;
    use tower::ServiceExt;

    kranz_engine::test_dirs::remove_git_config_at_exit();
    let temp = tempfile::tempdir().unwrap();
    let host = crate::MissionHost::with_backend(
        temp.path().to_owned(),
        Arc::new(kranz_engine::backend_mock::MockBackend::new()),
    );
    let catalog = Arc::new(crate::MultiRepoHost::with_host(Arc::new(host)));
    let context = catalog.compatibility_context().unwrap();
    let app = crate::router_with_multi_repo_host_and_addr(
        catalog,
        None,
        crate::MutationAuthority::new("tok").unwrap(),
        None,
        true,
        false,
    );
    let mut held = Vec::new();
    for _ in 0..limit {
        let work = pool(&context);
        let (started, ready) = tokio::sync::oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let task = tokio::spawn(async move {
            work.run(move || {
                started.send(()).unwrap();
                let _ = wait.recv_timeout(Duration::from_secs(10));
                Ok(())
            })
            .await
        });
        ready.await.unwrap();
        held.push((release, task));
    }
    for uri in [
        format!("/api/hooks/{name}"),
        format!("/api/repos/{}/hooks/{name}", context.id()),
    ] {
        let request = Request::post(uri)
            .header("content-type", "application/json")
            .header("sentry-hook-resource", "issue")
            .body(Body::from("{}"))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
    let request = Request::get("/api/missions")
        .header("x-kranz-token", "tok")
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.oneshot(request).await.unwrap().status(), StatusCode::OK);
    for (release, task) in held {
        release.send(()).unwrap();
        task.await.unwrap().unwrap();
    }
}

/// Deterministic proof that `github_hook`/`sentry_hook` load their config off
/// the blocking pool: on a `current_thread` runtime, a request whose config
/// file is a FIFO must not starve a concurrent probe task. On the
/// pre-fix code (a synchronous `std::fs::read_to_string` on the single
/// runtime worker thread) the open-for-read call wedges that thread before
/// the probe's timer is ever polled, so the probe never arrives.
#[cfg(all(test, unix))]
mod blocking_pool_tests {
    use super::*;
    use crate::{router_with_host, MissionHost, MutationAuthority};
    use axum::body::Body;
    use axum::http::Request;
    use kranz_engine::backend::AgentBackend;
    use kranz_engine::backend_mock::MockBackend;
    use std::io::Write;
    use std::process::Command;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;
    use tower::ServiceExt;

    /// A temp repo whose `.kranz/config.json` is a FIFO: a config-load read
    /// blocks there until someone writes to the other end.
    fn fifo_repo() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let dir = tempfile::tempdir().expect("create tempdir");
        let root = dir.path().to_path_buf();
        let kranz = root.join(".kranz");
        std::fs::create_dir_all(&kranz).expect("create .kranz");
        let fifo = kranz.join("config.json");
        let status = Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("spawn mkfifo");
        assert!(status.success(), "mkfifo failed");
        (dir, root, fifo)
    }

    /// Opens `fifo` for write and writes a tiny valid JSON body, unblocking
    /// whichever side (fixed or buggy) is reading it. Run on its own thread
    /// so a handler that never opened the FIFO cannot hang the caller; the
    /// caller bounds how long it waits for this to finish.
    fn release_fifo(fifo: std::path::PathBuf) -> mpsc::Receiver<()> {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            if let Ok(mut file) = std::fs::OpenOptions::new().write(true).open(&fifo) {
                let _ = file.write_all(b"{}");
            }
            let _ = tx.send(());
        });
        rx
    }

    /// Drives `request` through the real router on a dedicated
    /// `current_thread` runtime, probing after 50ms whether that runtime's
    /// single worker thread is still responsive. Always releases the FIFO
    /// afterward (bounded) so neither the handler's task nor the runtime
    /// thread can hang the test. Returns whether the probe made it through.
    fn probe_while_blocked_on_fifo(
        root: std::path::PathBuf,
        fifo: std::path::PathBuf,
        request: Request<Body>,
    ) -> bool {
        let (probe_tx, probe_rx) = mpsc::channel::<()>();
        let (done_tx, done_rx) = mpsc::channel::<()>();
        thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("build current_thread runtime");
            rt.block_on(async move {
                let backend: std::sync::Arc<dyn AgentBackend> =
                    std::sync::Arc::new(MockBackend::with_scripts(vec![]));
                let host = MissionHost::with_backend(root, backend);
                let authority = MutationAuthority::new("tok").unwrap();
                let app = router_with_host(host, None, authority);
                let handler_task = tokio::spawn(async move {
                    let _ = app.oneshot(request).await;
                });
                tokio::time::sleep(Duration::from_millis(50)).await;
                let _ = probe_tx.send(());
                // Bounded: the test always releases the FIFO shortly after
                // the probe either arrives or times out, which lets this
                // complete well inside the deadline.
                let _ = tokio::time::timeout(Duration::from_secs(5), handler_task).await;
            });
            let _ = done_tx.send(());
        });

        let probe_arrived = probe_rx.recv_timeout(Duration::from_secs(5)).is_ok();

        // Always release the FIFO, regardless of the probe outcome, from a
        // helper thread bounded by its own timeout.
        let release_rx = release_fifo(fifo);
        let _ = release_rx.recv_timeout(Duration::from_secs(5));

        // Bound the wait for the runtime thread too.
        let _ = done_rx.recv_timeout(Duration::from_secs(5));

        probe_arrived
    }

    #[test]
    fn blocking_pool_hook_github_config_load_does_not_starve_the_runtime() {
        let (_dir, root, fifo) = fifo_repo();
        let request = Request::builder()
            .method("POST")
            .uri("/api/hooks/github")
            .header("content-type", "application/json")
            .header("x-github-event", "workflow_run")
            .body(Body::from(json!({}).to_string()))
            .unwrap();
        assert!(
            probe_while_blocked_on_fifo(root, fifo, request),
            "probe task never ran while github_hook read its FIFO config; \
             config load is not on the blocking pool"
        );
    }

    #[test]
    fn blocking_pool_hook_sentry_config_load_does_not_starve_the_runtime() {
        let (_dir, root, fifo) = fifo_repo();
        let request = Request::builder()
            .method("POST")
            .uri("/api/hooks/sentry")
            .header("content-type", "application/json")
            .header("sentry-hook-resource", "issue")
            .body(Body::from(json!({}).to_string()))
            .unwrap();
        assert!(
            probe_while_blocked_on_fifo(root, fifo, request),
            "probe task never ran while sentry_hook read its FIFO config; \
             config load is not on the blocking pool"
        );
    }
}
