//! `GET /api/tickets` and `GET /api/tickets/:slug` — read-only backlog
//! surface over `.kranz/tickets/` (docs/protocol.md). Every ticket is
//! re-parsed from disk per request, matching the rest of this crate's
//! no-cache discipline.

use crate::error::ApiError;
use crate::read_work::ReadWork;
use crate::ServerState;
use axum::body::Bytes;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use kranz_engine::ticket::Ticket;
use serde_json::{json, Value};
use std::sync::Arc;

/// `GET /api/tickets` — a summary row per parseable ticket under
/// `.kranz/tickets/`: slug, priority, pipeline state, title, and blockedBy.
pub(crate) async fn list_tickets(
    Extension(reads): Extension<ReadWork>,
    State(server): State<Arc<ServerState>>,
) -> Result<Json<Value>, ApiError> {
    reads
        .run(move || {
            let rows: Vec<Value> = Ticket::list(server.host.repo_root())
                .iter()
                .map(|ticket| ticket_summary_json(server.host.repo_root(), ticket))
                .collect();
            Ok(Json(Value::Array(rows)))
        })
        .await
}

/// `GET /api/tickets/:slug` — the full parsed ticket plus `needsContext`
/// (the orchestrator's clarifying questions, if any were appended) and
/// `wrongPlan` (the planner's escalation reason, likewise). 400 for an
/// invalid/traversal slug (checked at the route boundary before any
/// filesystem access), 404 for a slug with no ticket file.
pub(crate) async fn get_ticket(
    Extension(reads): Extension<ReadWork>,
    State(server): State<Arc<ServerState>>,
    UrlPath(slug): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    reads
        .run(move || {
            Ticket::ensure_valid_slug(&slug)
                .map_err(|e| ApiError::bad_request(format!("invalid ticket slug '{slug}': {e}")))?;

            let path = Ticket::tickets_dir(server.host.repo_root()).join(format!("{slug}.md"));
            if !path.is_file() {
                return Err(ApiError::not_found(format!("unknown ticket '{slug}'")));
            }
            let ticket = Ticket::load(&path)
                .map_err(|e| ApiError::internal(format!("failed to parse ticket '{slug}': {e}")))?;

            Ok(Json(ticket_full_json(server.host.repo_root(), &ticket)))
        })
        .await
}

/// The consent actor the server assigns to serve-mutated signal records;
/// callers may never supply their own.
const SERVE_CONSENT_ACTOR: &str = "serve:mutation-capability";

/// `POST /api/tickets/:slug/draft` — long-running: mirrors `POST
/// /api/missions/:id/start` by creating the planning mission synchronously
/// (so a real mission id is available for the response) and spawning the
/// draft turns as a background task via [`kranz_server::MissionHost::draft_async`].
/// `202 {"missionId":"m-…"}`; progress is observable over that mission's
/// `GET /api/missions/:id/ws` feed and the terminal outcome (Review vs
/// NeedsContext) via `GET /api/tickets/:slug`. 400 for an invalid slug, 404
/// for a missing ticket — both checked synchronously before anything spawns.
pub(crate) async fn draft_ticket(
    State(server): State<Arc<ServerState>>,
    UrlPath(slug): UrlPath<String>,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    Ticket::ensure_valid_slug(&slug)
        .map_err(|e| ApiError::bad_request(format!("invalid ticket slug '{slug}': {e}")))?;
    let claim = server.host.claim_draft(&slug)?;
    if !body.is_empty() && !body.iter().all(|b| b.is_ascii_whitespace()) {
        let value = crate::host::parse_body(&body)?;
        if value.get("actor").is_some() {
            return Err(ApiError::unprocessable(
                "consent actor is assigned by the server",
            ));
        }
        let consent_signal = value
            .get("consentSignal")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let traced_from_mission = value
            .get("tracedFromMission")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if consent_signal || traced_from_mission.is_some() {
            let repo_root = server.host.repo_root().clone();
            let slug_for_consent = slug.clone();
            tokio::task::spawn_blocking(move || -> Result<(), ApiError> {
                if consent_signal {
                    kranz_engine::signals::proposal::consent_signal_proposal(
                        &repo_root,
                        &slug_for_consent,
                        SERVE_CONSENT_ACTOR,
                        traced_from_mission.as_deref(),
                        None,
                    )?;
                } else if let Some(traced) = traced_from_mission.as_deref() {
                    Ticket::seed_traced_from_mission(&repo_root, &slug_for_consent, traced)?;
                }
                Ok(())
            })
            .await
            .map_err(|e| ApiError::internal(format!("draft consent task panicked: {e}")))??;
        }
    }
    let mission_id = server.host.draft_async_claimed(&slug, false, claim).await?;
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({ "missionId": mission_id })),
    ))
}

/// `GET /api/signals` — read-only projection over `.kranz/signals/ledger.jsonl`
/// (`signal-intake-10-surfaces`). Requires read authority (`serve.read.token`
/// or `serve.token`).
pub(crate) async fn list_signals(
    Extension(reads): Extension<ReadWork>,
    State(server): State<Arc<ServerState>>,
) -> Result<Json<Value>, ApiError> {
    reads
        .run(move || {
            let repo_root = server.host.repo_root();
            let entries = kranz_engine::signals::ledger::SignalLedger::read_entries(repo_root)?;
            Ok(Json(project_signals_json(repo_root, &entries)))
        })
        .await
}

/// `POST /api/tickets` — create a ticket from `{"slug", "title", "goal"?,
/// "context"?}`. Scaffolds `.kranz/tickets/<slug>.md` via
/// [`kranz_engine::ticket::Ticket::scaffold`] — the same template the CLI's
/// `kranz ticket new` uses, so goal/context land in the ticket body and a
/// subsequent `GET /api/tickets/:slug` round-trips them. 400 for an invalid
/// slug or a missing/blank `title`, 409 if the slug already has a ticket,
/// `201` with the created ticket's summary JSON (same shape as a list row).
pub(crate) async fn create_ticket(
    State(server): State<Arc<ServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    let value = crate::host::parse_body(&body)?;
    let slug = value
        .get("slug")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError::bad_request("missing required field 'slug'"))?
        .to_string();
    let title = value
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError::bad_request("missing required field 'title'"))?
        .to_string();
    let goal = value
        .get("goal")
        .and_then(Value::as_str)
        .map(str::to_string);
    let context = value
        .get("context")
        .and_then(Value::as_str)
        .map(str::to_string);

    Ticket::ensure_valid_slug(&slug)
        .map_err(|e| ApiError::bad_request(format!("invalid ticket slug '{slug}': {e}")))?;

    let repo_root = server.host.repo_root().clone();
    let summary = tokio::task::spawn_blocking(move || -> Result<Value, ApiError> {
        let path = Ticket::scaffold(
            &repo_root,
            &slug,
            &title,
            goal.as_deref(),
            context.as_deref(),
        )?;
        let ticket = Ticket::load(&path).map_err(|e| {
            ApiError::internal(format!("failed to parse scaffolded ticket '{slug}': {e}"))
        })?;
        Ok(ticket_summary_json(&repo_root, &ticket))
    })
    .await
    .map_err(|e| ApiError::internal(format!("create ticket task panicked: {e}")))??;

    Ok((StatusCode::CREATED, Json(summary)))
}

/// `POST /api/tickets/:slug/approve` — optional body
/// `{"force": bool, "missionId": "m-…"}` (`force` default `false`) →
/// `200 {"approved":true,"missionId":"m-…"}`. `missionId`, when sent, is the
/// drafted mission the caller reviewed: 409 if the ticket no longer points at
/// it (re-drafted elsewhere), so nothing unseen is queued. Runs the
/// same gate the CLI's `kranz ticket approve` runs
/// ([`kranz_engine::deps::approve_ticket`]): 409 naming the unsatisfied
/// blocker when blocked and `force` is false; 409 with the cycle path on a
/// `blocked-by` cycle even when `force` is true; 409 when the ticket is not
/// in Review.
pub(crate) async fn approve_ticket(
    State(server): State<Arc<ServerState>>,
    UrlPath(slug): UrlPath<String>,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    Ticket::ensure_valid_slug(&slug)
        .map_err(|e| ApiError::bad_request(format!("invalid ticket slug '{slug}': {e}")))?;
    let value = crate::host::parse_body(&body)?;
    let force = value.get("force").and_then(Value::as_bool).unwrap_or(false);
    // A review surface names the drafted mission it showed. If the ticket was
    // re-drafted from another surface since, the host refuses rather than
    // queue an unseen plan.
    let shown = match value.get("missionId") {
        Some(shown) => Some(
            shown
                .as_str()
                .ok_or_else(|| ApiError::bad_request("missionId must be a string"))?,
        ),
        None => None,
    };
    let approved = server
        .host
        .approve_ticket_on_blocking_pool(&slug, force, shown)
        .await?;
    Ok(Json(
        json!({ "approved": true, "missionId": approved.mission_id }),
    ))
}

/// Summary projection for the list route: no goal/context/body text, just
/// enough to render a backlog table.
fn ticket_summary_json(repo_root: &std::path::Path, ticket: &Ticket) -> Value {
    let state = Ticket::read_state(repo_root, &ticket.slug);
    json!({
        "slug": ticket.slug,
        "priority": ticket.priority,
        "state": state,
        "title": ticket.title,
        "blockedBy": ticket.blocked_by,
        "trigger": ticket.trigger,
        "signal": ticket.signal,
        "signalProposal": ticket.signal_proposal,
        "signalCandidates": ticket.signal_candidates,
        "tracedFromMission": ticket.traced_from_mission,
        "isBlocked": kranz_engine::deps::is_blocked(repo_root, &ticket.slug).unwrap_or(false),
        "missionId": Ticket::mission_for(repo_root, &ticket.slug),
        "merged": kranz_engine::merged::ticket_merged(repo_root, &ticket.slug),
    })
}

/// Full projection for the show route: every parsed field plus the derived
/// `needsContext` question list and the `wrongPlan` escalation reason.
fn ticket_full_json(repo_root: &std::path::Path, ticket: &Ticket) -> Value {
    let state = Ticket::read_state(repo_root, &ticket.slug);
    json!({
        "slug": ticket.slug,
        "title": ticket.title,
        "priority": ticket.priority,
        "schedule": ticket.schedule,
        "blockedBy": ticket.blocked_by,
        "goal": ticket.goal,
        "context": ticket.context,
        "scopingAnswers": ticket.scoping_answers,
        "acceptanceHints": ticket.acceptance_hints,
        "taskClass": ticket.task_class,
        "reviewArtifact": ticket.review_artifact,
        "reviewOutput": ticket.review_output,
        "trigger": ticket.trigger,
        "signal": ticket.signal,
        "signalProposal": ticket.signal_proposal,
        "signalCandidates": ticket.signal_candidates,
        "tracedFromMission": ticket.traced_from_mission,
        "state": state,
        "needsContext": needs_context_questions(&ticket.raw_body),
        "wrongPlan": wrong_plan_reason(&ticket.raw_body),
        "isBlocked": kranz_engine::deps::is_blocked(repo_root, &ticket.slug).unwrap_or(false),
        "missionId": Ticket::mission_for(repo_root, &ticket.slug),
        "merged": kranz_engine::merged::ticket_merged(repo_root, &ticket.slug),
    })
}

fn project_signals_json(
    repo_root: &std::path::Path,
    entries: &[kranz_engine::signals::ledger::SignalLedgerEntry],
) -> Value {
    use kranz_engine::signals::ledger::{DecisionOutcome, SignalRecordKind};
    use kranz_engine::ticket::TicketState;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct SignalProjection {
        signal_id: String,
        source: String,
        fingerprint: String,
        project: String,
        severity: String,
        environment: Option<String>,
        external_id: Option<String>,
        raw_sha256: String,
        received_at: Option<String>,
        status: String,
        reason: Option<String>,
        ticket_slug: Option<String>,
        dedupe_count: u64,
        candidate_missions: Vec<String>,
        confirmed_traced_mission: Option<String>,
        consented_at: Option<String>,
        consented_by: Option<String>,
        mission_id: Option<String>,
        events: Vec<Value>,
    }

    let mut by_id: BTreeMap<String, SignalProjection> = BTreeMap::new();
    let mut dropped: Vec<Value> = Vec::new();

    for entry in entries {
        let ts = entry.timestamp.to_rfc3339();
        let event_json = json!({
            "seq": entry.seq,
            "timestamp": ts,
            "record": entry.record,
        });
        match &entry.record {
            SignalRecordKind::Dropped {
                source,
                reason,
                delivery_id,
            } => {
                dropped.push(json!({
                    "seq": entry.seq,
                    "timestamp": ts,
                    "source": source,
                    "reason": reason,
                    "rawSha256": delivery_id.as_deref().unwrap_or(""),
                }));
            }
            SignalRecordKind::Received {
                signal_id,
                source,
                raw_sha256,
                ..
            } => {
                let proj = by_id.entry(signal_id.clone()).or_default();
                proj.signal_id = signal_id.clone();
                proj.source = source.clone();
                proj.raw_sha256 = raw_sha256.clone();
                if proj.received_at.is_none() {
                    proj.received_at = Some(ts);
                }
                if proj.status.is_empty() {
                    proj.status = "received".to_string();
                }
                proj.events.push(event_json);
            }
            SignalRecordKind::Triaged {
                signal_id,
                source,
                fingerprint,
                outcome,
                rule,
                dedupe_count,
                candidate_missions,
                project,
                severity,
                environment,
            } => {
                let proj = by_id.entry(signal_id.clone()).or_default();
                if proj.signal_id.is_empty() {
                    proj.signal_id = signal_id.clone();
                }
                proj.source = source.clone();
                proj.fingerprint = fingerprint.clone();
                if let Some(p) = project {
                    proj.project = p.clone();
                }
                if let Some(s) = severity {
                    proj.severity = s.clone();
                }
                if environment.is_some() {
                    proj.environment = environment.clone();
                }
                proj.dedupe_count = *dedupe_count;
                if !candidate_missions.is_empty() {
                    proj.candidate_missions = candidate_missions.clone();
                }
                match outcome {
                    DecisionOutcome::Parked => {
                        proj.status = "parked".to_string();
                        proj.reason = Some(rule.clone());
                    }
                    DecisionOutcome::NotACodeChange => {
                        proj.status = "not-a-code-change".to_string();
                        proj.reason = Some(rule.clone());
                    }
                    DecisionOutcome::Proposed => {
                        if proj.status != "consented" && proj.status != "closed" {
                            proj.status = "proposed".to_string();
                        }
                    }
                }
                proj.events.push(event_json);
            }
            SignalRecordKind::Proposed {
                signal_id,
                ticket_slug,
                fingerprint,
                dedupe_count,
            } => {
                let proj = by_id.entry(signal_id.clone()).or_default();
                if proj.signal_id.is_empty() {
                    proj.signal_id = signal_id.clone();
                }
                proj.fingerprint = fingerprint.clone();
                proj.ticket_slug = Some(ticket_slug.clone());
                proj.dedupe_count = *dedupe_count;
                if proj.status != "consented" && proj.status != "closed" {
                    proj.status = "proposed".to_string();
                }
                proj.events.push(event_json);
            }
            SignalRecordKind::Consented {
                signal_id,
                ticket_slug,
                actor,
                mission_id,
            } => {
                let proj = by_id.entry(signal_id.clone()).or_default();
                proj.signal_id = signal_id.clone();
                proj.ticket_slug = Some(ticket_slug.clone());
                proj.status = "consented".to_string();
                proj.consented_at = Some(ts);
                proj.consented_by = Some(actor.clone());
                if mission_id.is_some() {
                    proj.mission_id = mission_id.clone();
                }
                proj.events.push(event_json);
            }
            SignalRecordKind::Linked {
                signal_id,
                ticket_slug,
                traced_from_mission,
                ..
            } => {
                let proj = by_id.entry(signal_id.clone()).or_default();
                proj.signal_id = signal_id.clone();
                proj.ticket_slug = Some(ticket_slug.clone());
                proj.confirmed_traced_mission = Some(traced_from_mission.clone());
                proj.events.push(event_json);
            }
            SignalRecordKind::WriteBackPending {
                signal_id,
                external_id,
                ..
            }
            | SignalRecordKind::WriteBackConfirmed {
                signal_id,
                external_id,
                ..
            }
            | SignalRecordKind::WriteBackFailed {
                signal_id,
                external_id,
                ..
            } => {
                let proj = by_id.entry(signal_id.clone()).or_default();
                if proj.signal_id.is_empty() {
                    proj.signal_id = signal_id.clone();
                }
                proj.external_id = Some(external_id.clone());
                proj.events.push(event_json);
            }
        }
    }

    let mut signals: Vec<Value> = Vec::with_capacity(by_id.len());
    for proj in by_id.into_values() {
        let mut status = proj.status.clone();
        let mut mission_id = proj.mission_id.clone();
        if let Some(slug) = &proj.ticket_slug {
            if mission_id.is_none() {
                mission_id = Ticket::mission_for(repo_root, slug);
            }
            let ticket_state = Ticket::read_state(repo_root, slug);
            if matches!(
                ticket_state,
                TicketState::Done | TicketState::Superseded | TicketState::Wontfix
            ) {
                status = "closed".to_string();
            } else if status == "proposed" {
                if let Ok(t) = Ticket::load(&Ticket::md_path(repo_root, slug)) {
                    if !t.is_unconsented_signal_proposal() {
                        status = "consented".to_string();
                    }
                }
            }
        }
        signals.push(json!({
            "signalId": proj.signal_id,
            "source": proj.source,
            "fingerprint": proj.fingerprint,
            "project": proj.project,
            "severity": proj.severity,
            "environment": proj.environment,
            "externalId": proj.external_id,
            "rawSha256": proj.raw_sha256,
            "receivedAt": proj.received_at,
            "status": status,
            "reason": proj.reason,
            "ticketSlug": proj.ticket_slug,
            "dedupeCount": proj.dedupe_count,
            "candidateMissions": proj.candidate_missions,
            "confirmedTracedMission": proj.confirmed_traced_mission,
            "consentedAt": proj.consented_at,
            "consentedBy": proj.consented_by,
            "missionId": mission_id,
            "ledgerEntries": proj.events,
        }));
    }

    json!({
        "signals": signals,
        "dropped": dropped,
    })
}

/// Port of `kranz_cli::backlog::section_block`'s heading scan, but
/// returning the bare question strings (bullet items, marker stripped)
/// instead of the raw markdown block — a REST consumer wants data, not
/// text to re-render.
fn needs_context_questions(raw_body: &str) -> Vec<String> {
    let mut collecting = false;
    let mut out = Vec::new();
    for line in raw_body.lines() {
        let is_section = line.trim_start().starts_with("##");
        if collecting && is_section {
            break; // next section ends the block
        }
        if is_section
            && line
                .trim_start_matches('#')
                .trim()
                .to_ascii_lowercase()
                .starts_with("needs context")
        {
            collecting = true;
            continue;
        }
        if collecting {
            if let Some(item) = bullet_item(line) {
                out.push(item);
            }
        }
    }
    out
}

/// The planner's wrong-plan escalation reason: the text of the `## Wrong
/// plan (from orchestrator)` section (verbatim paragraph, not bullets), if
/// one was appended. Same heading-scan port family as
/// [`needs_context_questions`].
fn wrong_plan_reason(raw_body: &str) -> Option<String> {
    let mut collecting = false;
    let mut out: Vec<&str> = Vec::new();
    for line in raw_body.lines() {
        let is_section = line.trim_start().starts_with("##");
        if collecting && is_section {
            break; // next section ends the block
        }
        if is_section
            && line
                .trim_start_matches('#')
                .trim()
                .to_ascii_lowercase()
                .starts_with("wrong plan")
        {
            collecting = true;
            continue;
        }
        if collecting {
            out.push(line);
        }
    }
    let text = out.join("\n").trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// The content of a dash bullet (`- item`), trimmed, else None. Mirrors
/// `kranz_engine::ticket`'s private helper of the same name.
fn bullet_item(line: &str) -> Option<String> {
    let t = line.trim_start();
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(marker) {
            let item = rest.trim().to_string();
            if !item.is_empty() {
                return Some(item);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use kranz_engine::event_log::{EventLog, LockForce};
    use kranz_engine::events::EventKind;
    use kranz_engine::paths::MissionPaths;
    use kranz_engine::ticket::TicketState;
    use kranz_engine::types::{
        Assertion, AssertionCheck, MissionConfig, Plan, PlanFeature, PlanMilestone,
    };
    use std::path::{Path, PathBuf};
    use std::time::Duration;
    use tempfile::TempDir;
    use tower::ServiceExt;

    const TICKET_BODY: &str = "\
---
title: Sample
priority: 2
---

## Goal
Ship the thing.
";

    fn write_ticket(repo: &std::path::Path, slug: &str) {
        let dir = Ticket::tickets_dir(repo);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{slug}.md")), TICKET_BODY).unwrap();
    }

    fn load(repo: &std::path::Path, slug: &str) -> Ticket {
        Ticket::load(&Ticket::tickets_dir(repo).join(format!("{slug}.md"))).unwrap()
    }

    #[test]
    fn pipeline_summary_json_surfaces_recorded_mission_id() {
        let tmp = TempDir::new().unwrap();
        write_ticket(tmp.path(), "linked");
        Ticket::record_mission(tmp.path(), "linked", "m-abc123").unwrap();

        let ticket = load(tmp.path(), "linked");
        let json = ticket_summary_json(tmp.path(), &ticket);
        assert_eq!(json["missionId"], "m-abc123");
    }

    #[test]
    fn pipeline_full_json_surfaces_recorded_mission_id() {
        let tmp = TempDir::new().unwrap();
        write_ticket(tmp.path(), "linked");
        Ticket::record_mission(tmp.path(), "linked", "m-abc123").unwrap();

        let ticket = load(tmp.path(), "linked");
        let json = ticket_full_json(tmp.path(), &ticket);
        assert_eq!(json["missionId"], "m-abc123");
    }

    #[test]
    fn flight_rules_review_class_ticket_json_surfaces_artifact_contract() {
        let tmp = TempDir::new().unwrap();
        let dir = Ticket::tickets_dir(tmp.path());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("spec.md"),
            "---\ntitle: Review spec\ntask-class: spec-review\nreview-artifact: docs/spec.md\nreview-output: reviews/spec.md\n---\n\n## Goal\nReview it.\n",
        )
        .unwrap();
        let ticket = load(tmp.path(), "spec");
        let json = ticket_full_json(tmp.path(), &ticket);
        assert_eq!(json["taskClass"], "spec-review");
        assert_eq!(json["reviewArtifact"], "docs/spec.md");
        assert_eq!(json["reviewOutput"], "reviews/spec.md");
    }

    #[test]
    fn pipeline_missing_mission_id_is_null_in_both_projections() {
        let tmp = TempDir::new().unwrap();
        write_ticket(tmp.path(), "unlinked");

        let ticket = load(tmp.path(), "unlinked");
        assert_eq!(
            ticket_summary_json(tmp.path(), &ticket)["missionId"],
            Value::Null
        );
        assert_eq!(
            ticket_full_json(tmp.path(), &ticket)["missionId"],
            Value::Null
        );
    }

    async fn body_json(response: axum::response::Response) -> Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    fn post(uri: &str, body: Value) -> Request<Body> {
        Request::builder()
            .method("POST")
            .uri(uri)
            .header("content-type", "application/json")
            .header(crate::TOKEN_HEADER, "tok")
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    #[tokio::test]
    async fn pipeline_create_ticket_succeeds_and_appears_in_list_as_new() {
        let tmp = TempDir::new().unwrap();
        let app = crate::router_with_token(
            tmp.path().to_path_buf(),
            None,
            crate::MutationAuthority::new("tok").unwrap(),
        );

        let response = app
            .clone()
            .oneshot(post(
                "/api/tickets",
                json!({"slug": "new-thing", "title": "New Thing"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let created = body_json(response).await;
        assert_eq!(created["slug"], "new-thing");
        assert_eq!(created["title"], "New Thing");
        assert_eq!(created["state"], "new");
        assert_eq!(created["missionId"], Value::Null);

        let list_response = app
            .oneshot(
                Request::builder()
                    .uri("/api/tickets")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(list_response.status(), StatusCode::OK);
        let rows = body_json(list_response).await;
        let rows = rows.as_array().unwrap();
        let row = rows
            .iter()
            .find(|r| r["slug"] == "new-thing")
            .expect("created ticket present in list");
        assert_eq!(row["state"], "new");
    }

    #[tokio::test]
    async fn pipeline_create_ticket_invalid_slug_returns_400() {
        let tmp = TempDir::new().unwrap();
        let app = crate::router_with_token(
            tmp.path().to_path_buf(),
            None,
            crate::MutationAuthority::new("tok").unwrap(),
        );

        let response = app
            .oneshot(post(
                "/api/tickets",
                json!({"slug": "../escape", "title": "Bad"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn pipeline_create_ticket_duplicate_slug_returns_409() {
        let tmp = TempDir::new().unwrap();
        write_ticket(tmp.path(), "dup");
        let app = crate::router_with_token(
            tmp.path().to_path_buf(),
            None,
            crate::MutationAuthority::new("tok").unwrap(),
        );

        let response = app
            .oneshot(post(
                "/api/tickets",
                json!({"slug": "dup", "title": "Duplicate"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn pipeline_create_ticket_goal_and_context_round_trip_through_get() {
        let tmp = TempDir::new().unwrap();
        let app = crate::router_with_token(
            tmp.path().to_path_buf(),
            None,
            crate::MutationAuthority::new("tok").unwrap(),
        );

        let response = app
            .clone()
            .oneshot(post(
                "/api/tickets",
                json!({
                    "slug": "round-trip",
                    "title": "Round Trip",
                    "goal": "ship the thing",
                    "context": "some background",
                }),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);

        let get_response = app
            .oneshot(
                Request::builder()
                    .uri("/api/tickets/round-trip")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_response.status(), StatusCode::OK);
        let json = body_json(get_response).await;
        assert_eq!(json["goal"], "ship the thing");
        assert_eq!(json["context"], "some background");
    }

    // -----------------------------------------------------------------
    // `merged` bit on the ticket projection (F1.2)
    // -----------------------------------------------------------------

    static ENV_ISOLATION: std::sync::Once = std::sync::Once::new();

    /// Mask the host's global/system git config so identity, signing and
    /// hooks never leak into the throwaway repos (mirrors
    /// crates/server/tests/server_test.rs's isolate_git_env).
    fn isolate_git_env() {
        ENV_ISOLATION.call_once(|| {
            let missing = std::env::temp_dir().join(format!(
                "kranz-tickets-test-no-config-{}",
                std::process::id()
            ));
            std::env::set_var("GIT_CONFIG_GLOBAL", &missing);
            std::env::set_var("GIT_CONFIG_SYSTEM", &missing);
            if let Ok(ceiling) = std::fs::canonicalize(std::env::temp_dir()) {
                std::env::set_var("GIT_CEILING_DIRECTORIES", ceiling);
            }
        });
    }

    fn git_available() -> bool {
        std::process::Command::new("git")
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

    fn raw_git(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .expect("spawn git");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Fresh repo on branch `main` with one seed commit; returns
    /// (tempdir, canonicalized root, seed commit sha).
    fn init_repo() -> (TempDir, PathBuf, String) {
        let dir = TempDir::new().unwrap();
        let init = std::process::Command::new("git")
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
        let base_sha = raw_git(&root, &["rev-parse", "HEAD"]).trim().to_string();
        (dir, root, base_sha)
    }

    fn sample_plan() -> Plan {
        Plan {
            goal: "Ship the demo".into(),
            validation_contract: vec![Assertion {
                id: "a-1".into(),
                statement: "cargo test passes".into(),
                check: AssertionCheck::Command,
                command: Some("cargo test".into()),
                milestone: None,
                pty_script: None,
                negative_control: None,
                timeout_secs: None,
            }],
            milestones: vec![PlanMilestone {
                title: "M1".into(),
                features: vec![PlanFeature {
                    title: "F1".into(),
                    spec: "build the thing".into(),
                    validation_criteria: vec!["it works".into()],
                }],
            }],
            considered_alternatives: None,
            command_grants: vec![],
            touch_set: vec![],
            standards_manifest: None,
            reviewer_independence: None,
        }
    }

    /// Seed a mission whose plan is approved (base_sha pinned to the repo's
    /// seed commit) and whose event log then folds to `MissionStatus::Complete`.
    /// When `create_branch` and `merge_into_base` are both true, the mission
    /// branch is merged into `main` before the events are appended.
    fn seed_complete_mission(
        repo_root: &Path,
        id: &str,
        base_sha: &str,
        create_branch: bool,
        merge_into_base: bool,
    ) {
        let paths = MissionPaths::new(repo_root, id);
        let branch = format!("kranz/mission-{id}");
        let mut log = EventLog::acquire(&paths, id, Duration::ZERO, LockForce::No).unwrap();
        log.append(EventKind::MissionCreated {
            goal: "Ship the demo".into(),
            base_branch: "main".into(),
            mission_branch: branch.clone(),
            config: MissionConfig::default(),
        })
        .unwrap();
        log.append(EventKind::PlanApproved {
            plan: sample_plan(),
            base_sha: Some(base_sha.to_string()),
        })
        .unwrap();
        log.append(EventKind::MissionCompleted {}).unwrap();
        drop(log);

        if create_branch {
            raw_git(repo_root, &["checkout", "-b", &branch, base_sha]);
            std::fs::write(repo_root.join("feature.txt"), "new feature\n").unwrap();
            raw_git(repo_root, &["add", "--", "feature.txt"]);
            raw_git(repo_root, &["commit", "-m", "add feature"]);
            raw_git(repo_root, &["checkout", "main"]);
            if merge_into_base {
                raw_git(repo_root, &["merge", "--no-ff", "--no-edit", &branch]);
            }
        }
    }

    #[tokio::test]
    async fn ticket_projection_merged_false_for_done_ticket_on_unmerged_mission() {
        if !setup() {
            return;
        }
        let (_dir, repo_root, base_sha) = init_repo();
        write_ticket(&repo_root, "unmerged-work");
        Ticket::record_mission(&repo_root, "unmerged-work", "m-unmerged").unwrap();
        Ticket::write_state(&repo_root, "unmerged-work", TicketState::Done, None).unwrap();
        seed_complete_mission(&repo_root, "m-unmerged", &base_sha, true, false);

        let app = crate::router(repo_root.clone(), None);

        let list_response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/tickets")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(list_response.status(), StatusCode::OK);
        let rows = body_json(list_response).await;
        let row = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["slug"] == "unmerged-work")
            .expect("ticket present in list");
        assert_eq!(row["merged"], false);

        let show_response = app
            .oneshot(
                Request::builder()
                    .uri("/api/tickets/unmerged-work")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(show_response.status(), StatusCode::OK);
        let json = body_json(show_response).await;
        assert_eq!(json["merged"], false);
    }

    #[tokio::test]
    async fn ticket_projection_merged_true_for_done_ticket_on_merged_mission() {
        if !setup() {
            return;
        }
        let (_dir, repo_root, base_sha) = init_repo();
        write_ticket(&repo_root, "merged-work");
        Ticket::record_mission(&repo_root, "merged-work", "m-merged").unwrap();
        Ticket::write_state(&repo_root, "merged-work", TicketState::Done, None).unwrap();
        seed_complete_mission(&repo_root, "m-merged", &base_sha, true, true);

        let app = crate::router(repo_root.clone(), None);

        let list_response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/tickets")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(list_response.status(), StatusCode::OK);
        let rows = body_json(list_response).await;
        let row = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["slug"] == "merged-work")
            .expect("ticket present in list");
        assert_eq!(row["merged"], true);

        let show_response = app
            .oneshot(
                Request::builder()
                    .uri("/api/tickets/merged-work")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(show_response.status(), StatusCode::OK);
        let json = body_json(show_response).await;
        assert_eq!(json["merged"], true);
    }

    #[tokio::test]
    async fn ticket_projection_merged_null_for_new_unlinked_ticket() {
        let tmp = TempDir::new().unwrap();
        write_ticket(tmp.path(), "fresh");
        let app = crate::router(tmp.path().to_path_buf(), None);

        let list_response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/tickets")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(list_response.status(), StatusCode::OK);
        let rows = body_json(list_response).await;
        let row = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["slug"] == "fresh")
            .expect("ticket present in list");
        assert!(row["merged"].is_null());

        let show_response = app
            .oneshot(
                Request::builder()
                    .uri("/api/tickets/fresh")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(show_response.status(), StatusCode::OK);
        let json = body_json(show_response).await;
        assert!(json["merged"].is_null());
    }
}

/// Deterministic proof that the ticket mutation handlers load their
/// blocking-pool-bound file (config for draft, the `.status` sidecar for
/// create, the ticket `.md` for approve) off the tokio worker thread: on a
/// `current_thread` runtime, a probe task must still make progress while the
/// handler is stalled reading a FIFO standing in for that file. On
/// unfixed code (a synchronous read inline in the async handler) the FIFO's
/// open-for-read call wedges the runtime's single worker thread before the
/// probe's timer is ever polled, so the probe never arrives. Mirrors the
/// FIFO technique in `hooks.rs`'s `blocking_pool_tests`, duplicated here
/// since that module is private to `hooks.rs`.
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

    /// Turns `path` into a FIFO (creating parent directories as needed): a
    /// read there blocks until someone writes to the other end.
    fn make_fifo(path: &std::path::Path) {
        std::fs::create_dir_all(path.parent().unwrap()).expect("create parent dir");
        let status = Command::new("mkfifo")
            .arg(path)
            .status()
            .expect("spawn mkfifo");
        assert!(status.success(), "mkfifo failed");
    }

    /// Opens `fifo` for write and writes `content`, unblocking whichever side
    /// is reading it. Run on its own thread so a handler that never opened
    /// the FIFO cannot hang the caller; the caller bounds how long it waits
    /// for this to finish.
    fn release_fifo(fifo: std::path::PathBuf, content: &'static [u8]) -> mpsc::Receiver<()> {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            if let Ok(mut file) = std::fs::OpenOptions::new().write(true).open(&fifo) {
                let _ = file.write_all(content);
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
        fifo_content: &'static [u8],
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
        let release_rx = release_fifo(fifo, fifo_content);
        let _ = release_rx.recv_timeout(Duration::from_secs(5));

        // Bound the wait for the runtime thread too.
        let _ = done_rx.recv_timeout(Duration::from_secs(5));

        probe_arrived
    }

    const DRAFT_TICKET_BODY: &str = "\
---
title: Blocking pool draft
priority: 2
---

## Goal
Ship it.
";

    #[test]
    fn blocking_pool_ticket_draft_config_load_does_not_starve_the_runtime() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path().to_path_buf();
        let tickets_dir = Ticket::tickets_dir(&root);
        std::fs::create_dir_all(&tickets_dir).unwrap();
        std::fs::write(tickets_dir.join("standalone.md"), DRAFT_TICKET_BODY).unwrap();
        let fifo = root.join(".kranz").join("config.json");
        make_fifo(&fifo);

        let request = Request::builder()
            .method("POST")
            .uri("/api/tickets/standalone/draft")
            .header(crate::TOKEN_HEADER, "tok")
            .body(Body::empty())
            .unwrap();
        assert!(
            probe_while_blocked_on_fifo(root, fifo, b"{}", request),
            "probe task never ran while draft_ticket read its FIFO config; \
             draft's blocking segment is not on the blocking pool"
        );
    }

    #[test]
    fn blocking_pool_ticket_create_status_sidecar_read_does_not_starve_the_runtime() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path().to_path_buf();
        let tickets_dir = Ticket::tickets_dir(&root);
        std::fs::create_dir_all(&tickets_dir).unwrap();
        // Pre-create the NEW ticket's `.status` sidecar as a FIFO.
        // `Ticket::scaffold` only ever creates/writes the `.md` file, so this
        // is untouched until `ticket_summary_json`'s `Ticket::read_state`
        // reads it while building the 201 response.
        let fifo = tickets_dir.join("new-thing.status");
        make_fifo(&fifo);

        let request = Request::builder()
            .method("POST")
            .uri("/api/tickets")
            .header("content-type", "application/json")
            .header(crate::TOKEN_HEADER, "tok")
            .body(Body::from(
                json!({"slug": "new-thing", "title": "New Thing"}).to_string(),
            ))
            .unwrap();
        assert!(
            probe_while_blocked_on_fifo(root, fifo, br#"{"state":"new"}"#, request),
            "probe task never ran while create_ticket read its FIFO status sidecar; \
             create's blocking segment is not on the blocking pool"
        );
    }

    const APPROVE_TICKET_BODY: &str = "\
---
title: Blocking pool approve
priority: 2
---

## Goal
Ship it.
";

    #[test]
    fn blocking_pool_ticket_approve_ticket_file_read_does_not_starve_the_runtime() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path().to_path_buf();
        let tickets_dir = Ticket::tickets_dir(&root);
        std::fs::create_dir_all(&tickets_dir).unwrap();
        std::fs::write(
            tickets_dir.join("standalone.status"),
            r#"{"state":"review"}"#,
        )
        .unwrap();
        // The ticket `.md` itself is the FIFO: `deps::approve_reviewed_ticket`
        // -> `deps::approve_ticket` calls `Ticket::load` on it before any
        // other file access.
        let fifo = tickets_dir.join("standalone.md");
        make_fifo(&fifo);

        let request = Request::builder()
            .method("POST")
            .uri("/api/tickets/standalone/approve")
            .header(crate::TOKEN_HEADER, "tok")
            .body(Body::empty())
            .unwrap();
        assert!(
            probe_while_blocked_on_fifo(root, fifo, APPROVE_TICKET_BODY.as_bytes(), request),
            "probe task never ran while approve_ticket read its FIFO ticket file; \
             approve's blocking segment is not on the blocking pool"
        );
    }
}
