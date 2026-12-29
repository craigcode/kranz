//! Unsigned projection of the exact event snapshot and the bundle index.
//! Never take plan bytes from the checkout or publish a shell command,
//! finding narrative, principal ID, or transcript in the Statement.

use super::{sha256_hex, to_json_bytes, EvidenceManifest, MANIFEST_FILE};
use crate::event_log::BundleLog;
use crate::events::{Event, EventKind};
use crate::gate_evaluation::{lifecycle::Outcome, protocol::Subject};
use crate::git_ops::GitRepo;
use crate::provenance::ProvenanceChain;
use crate::types::Role;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

const TYPE: &str = "https://in-toto.io/Statement/v1";
const PREDICATE: &str = "https://github.com/craigcode/kranz/attestation/mission/v0.1";

pub(super) struct Subjects {
    head: String,
    source: &'static str,
    tree: String,
    merge: Option<String>,
}

pub(super) fn resolve_subjects(
    root: &Path,
    chain: &ProvenanceChain,
    events: &[Event],
) -> Option<Subjects> {
    // Do not discover an enclosing repository when exporting copied logs.
    let dot_git = root.join(".git").symlink_metadata().ok()?;
    if !(dot_git.is_dir() || dot_git.is_file())
        || [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        ]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
    {
        return None;
    }
    let repo = GitRepo::open(root).ok()?;
    // The same pin merge enforces wins even after branch deletion or
    // movement. Never substitute a live branch for a missing pinned object.
    let (head, source) = if let Some(pin) = crate::merge::validated_tip(events) {
        (pin.to_ascii_lowercase(), "validated-tip")
    } else {
        let name = chain.mission_branch.as_deref()?;
        if Some(name) == chain.base_branch.as_deref()
            || name == "HEAD"
            || events.iter().any(|event| {
                matches!(&event.kind,
                EventKind::OrchestratorDecision {summary, ..}
                if summary.starts_with(crate::merge::VALIDATED_TIP_DECISION))
            })
        {
            return None;
        }
        let head = repo.evidence_branch(name)?;
        if chain.base_sha.is_none()
            && chain
                .base_branch
                .as_deref()
                .and_then(|base| repo.evidence_branch(base))
                .as_ref()
                == Some(&head)
        {
            return None;
        }
        (head, "local-branch")
    };
    let tree = repo.evidence_tree(&head, chain.base_sha.as_deref())?;
    let merge = chain
        .base_branch
        .as_deref()
        .and_then(|name| repo.evidence_merge(&head, name));
    Some(Subjects {
        head,
        source,
        tree,
        merge,
    })
}

/// Consult the same verified bytes for fields whose replay defaults
/// would otherwise look like recorded observations on older missions.
fn raw_payload(line: &[u8]) -> anyhow::Result<Value> {
    let mut raw: Value = serde_json::from_str(&String::from_utf8_lossy(line))?;
    Ok(raw["payload"].take())
}

/// Only copy a recorded actor *class*. An authenticated Slack principal,
/// a reason or an arbitrary command can contain private identifying text.
fn decision(event: &Event, line: &[u8]) -> anyhow::Result<Option<Value>> {
    use EventKind::*;
    let mut row = match &event.kind {
        PlanApproved { approval, plan, .. } => {
            let mut row = serde_json::to_value(crate::approval::ApprovalRecord::new(
                event.seq,
                approval.as_ref(),
            ))?;
            row["planSha256"] = json!(sha256_hex(&serde_json::to_vec(plan)?));
            row
        }
        PlanRevised { revision, plan } => json!({
            "revision": revision,
            "planSha256": sha256_hex(&serde_json::to_vec(plan)?),
        }),
        PlanRevisionRejected { revision, .. } => json!({"revision": revision}),
        OrchestratorDecision { summary, .. } => {
            // Only the engine's waiver marker carries this meaning. The
            // rest of the summary and the reasons are free-form prose.
            let count = summary
                .strip_prefix("waived ")
                .and_then(|rest| rest.split_once(" finding(s): "))
                .and_then(|(n, _)| n.parse::<u64>().ok())
                .filter(|n| *n > 0);
            let Some(count) = count else { return Ok(None) };
            json!({"source": "orchestrator", "waivedFindings": count})
        }
        GrantApproved { kind, .. } | GrantDenied { kind, .. } => {
            // A missing historical kind replays as Command, but the producer
            // never supplied that information.
            let payload = raw_payload(line)?;
            json!({"grantKind": payload.get("kind").map(|_| kind)})
        }
        PermissionResolved { resolution } => json!({
            "actorClass": serde_json::to_value(&resolution.actor)?["kind"],
            "allow": resolution.allow, "requestId": resolution.request_id,
        }),
        StandardsWaiverApproved {
            rule_id,
            approval_seq,
            surface,
            approver,
            ..
        }
        | StandardsAttestationApproved {
            rule_id,
            approval_seq,
            surface,
            approver,
            ..
        } => {
            json!({
                "ruleId": rule_id, "approvalSeq": approval_seq, "source": surface,
                "actorClass": (approver == "local-operator").then_some("local-operator"),
            })
        }
        TierEscalated {
            milestone_id,
            from,
            to,
            ..
        } => json!({"milestoneId": milestone_id,"from": from,"to": to}),
        WorkerEscalated {
            run_id, from, to, ..
        } => json!({"runId": run_id,"from": from,"to": to}),
        MilestoneUnblocked { milestone_id, .. } => json!({"milestoneId": milestone_id}),
        QuestionAnswered {
            via, question_id, ..
        } => json!({"source": via, "questionId":question_id}),
        DivergenceResolved {
            selected,
            decided_by,
            ..
        } => json!({
            "selected": selected, "actorClass": (decided_by == "operator").then_some("operator"),
        }),
        GateResolutionRecorded { resolution } => {
            let actor = resolution
                .consent
                .as_ref()
                .map(|consent| serde_json::to_value(&consent.actor))
                .transpose()?;
            json!({
                "attemptId":resolution.attempt_id, "disposition":resolution.disposition,
                "actorClass":actor.map(|mut a| a["kind"].take()),
                "allow":resolution.consent.as_ref().map(|c| c.allow),
            })
        }
        _ => return Ok(None),
    };
    row["seq"] = json!(event.seq);
    row["type"] = json!(event.kind.type_name());
    if row.get("source").is_none() {
        row["source"] = Value::Null;
    }
    if row.get("actorClass").is_none() {
        row["actorClass"] = Value::Null;
    }
    Ok(Some(row))
}

/// An evaluator verdict and the engine disposition are different facts.
/// Keep unsuccessful attempts too, with their own candidate and integration
/// tree, so a prior attempt cannot silently become the merge's verdict.
fn merge_gates(chain: &ProvenanceChain) -> Option<Vec<Value>> {
    let gates: Vec<_> = chain
        .gate_evaluations
        .iter()
        .filter_map(|rec| {
            let params = &rec.requested.request.params;
            let Subject::Integration {
                candidate_commit,
                live_base_commit,
                integration_tree,
                ..
            } = &params.subject
            else {
                return None;
            };
            let result = rec
                .finished
                .as_ref()
                .and_then(|finished| match &finished.outcome {
                    Outcome::Evaluated { result, .. } => Some(result),
                    Outcome::Error { .. } => None,
                });
            Some(json!({
                "seq":rec.requested_seq, "gateId":params.gate_id, "attemptId":params.attempt_id,
                "producer":"validator", "candidateCommit":candidate_commit.value,
                "liveBaseCommit":live_base_commit.value, "integrationTree":integration_tree.value,
                "verdict":result.and_then(|r| r.verdict), "status":result.map(|r| r.status),
                "disposition":rec.resolution.as_ref().map(|r| r.disposition),
                "consumed":rec.consumed.is_some(),
            }))
        })
        .collect();
    (!gates.is_empty()).then_some(gates)
}

/// Fold in event order. A validator's successful session means its report
/// parsed, even when it returned findings. Keep the run result separate from
/// what it actually judged. Missing reports and absent verdicts stay null.
fn predicate(log: &BundleLog, chain: &ProvenanceChain) -> anyhow::Result<Value> {
    use EventKind::*;
    let mut decisions = Vec::new();
    let mut sessions = Vec::new();
    let mut runs = BTreeMap::new();
    let mut results = Vec::new();
    let mut fingerprints = Vec::new();
    let mut plan = Value::Null;
    for (event, line) in log.events.iter().zip(log.bytes.split(|b| *b == b'\n')) {
        let seq = event.seq;
        let kind = event.kind.type_name();
        if let Some(row) = decision(event, line)? {
            if let Some(digest) = row.get("planSha256") {
                plan = digest.clone();
            }
            decisions.push(row);
        }
        match &event.kind {
            WorkerSpawned {
                run_id,
                role,
                backend,
                sdk_session_id,
                model,
                milestone_id,
                ..
            } => {
                sessions.push(json!({
                    "seq":seq, "role":role, "runId":run_id, "sessionId":sdk_session_id,
                    "milestoneId":milestone_id, "backend":backend, "model":model,
                }));
                // Reused IDs have no unambiguous producer.
                runs.entry(run_id)
                    .and_modify(|entry| *entry = None)
                    .or_insert(Some((*role, milestone_id)));
            }
            WorkerCompleted {
                run_id,
                result,
                report,
                ..
            } => {
                let Some((role, milestone_id)) = runs.get(run_id).copied().flatten() else {
                    continue;
                };
                let producer = match role {
                    Role::Orchestrator => continue,
                    Role::Worker => "worker",
                    Role::ValidatorFunctional | Role::ValidatorScrutiny => "validator",
                };
                let verdict = report
                    .as_ref()
                    .filter(|_| role == Role::Worker)
                    .map(|r| r.result);
                results.push(json!({
                    "seq":seq, "type":kind, "producer":producer, "role":role,
                    "runId":run_id, "milestoneId":milestone_id,
                    "runResult":result, "verdict":verdict,
                }));
            }
            ValidationFinding {
                run_id,
                milestone_id,
                finding,
            }
            | ValidationFindingNotDue {
                run_id,
                milestone_id,
                finding,
                ..
            } => {
                let role = runs.get(run_id).copied().flatten().map(|(role, _)| role);
                let producer = match role {
                    Some(Role::ValidatorFunctional | Role::ValidatorScrutiny) => "validator",
                    None if run_id == crate::reducer::ENGINE_RUN_ID => "engine",
                    _ => continue,
                };
                results.push(json!({
                    "seq":seq, "type":kind, "producer":producer, "role":role,
                    "runId":run_id, "milestoneId":milestone_id,
                    "severity":finding.severity, "verdict":"finding",
                }));
            }
            ValidationConfirm {
                milestone_id,
                local_run_id,
                confirm_run_id,
                confirmed,
                disagreements,
                ..
            } => {
                // A judgment-only confirmation has no assertion IDs. Older
                // events omitted this field, so don't manufacture a false.
                let raw = raw_payload(line)?;
                results.push(json!({
                    "seq":seq, "type":kind, "producer":"validator", "milestoneId":milestone_id,
                    "localRunId":local_run_id, "confirmRunId":confirm_run_id,
                    "confirmed":confirmed, "disagreements":disagreements.len(), "verdict":null,
                    "judgmentOpportunity":raw["judgmentOpportunity"].as_bool(),
                }));
            }
            ContractCommandResult {
                milestone_id,
                result,
            } => {
                // Serde defaults missing booleans to false. Preserve absence
                // from old log lines instead of turning it into a verdict.
                let raw = raw_payload(line)?;
                let raw = &raw["result"];
                let verdict = raw["passed"]
                    .as_bool()
                    .map(|pass| if pass { "pass" } else { "fail" });
                results.push(json!({
                    "seq":seq, "type":kind, "producer":"engine", "milestoneId":milestone_id,
                    "assertionId":result.assertion_id, "stage":result.stage, "verdict":verdict,
                    "exitCode":result.exit_code, "signal":result.signal,
                    "timedOut":raw["timedOut"].as_bool(), "couldNotStart":raw["couldNotStart"].as_bool(),
                    "failureDigest":result.failure_digest,
                }));
            }
            ValidationPtyTranscript {
                milestone_id,
                assertion_id,
                verdict,
                ..
            } => results.push(json!({
                "seq":seq, "type":kind, "producer":"engine", "milestoneId":milestone_id,
                "assertionId":assertion_id, "verdict":verdict,
            })),
            GateResult {
                gate,
                surface,
                kind: gate_kind,
                verdict,
                ..
            } => {
                let producer = match gate_kind {
                    crate::gate::GateKind::Deterministic => "engine",
                    crate::gate::GateKind::ModelJudged => "validator",
                };
                results.push(json!({
                    "seq":seq, "type":kind, "producer":producer, "gate":gate,
                    "surface":surface, "verdict":verdict,
                }));
            }
            SecretRedacted { fingerprint, .. } => fingerprints.push(fingerprint),
            _ => {}
        }
    }
    let verification = match (log.chained_from, log.authenticated_from) {
        (Some(1), Some(1)) => "sealed",
        (Some(1), _) => "chain-only",
        _ => "legacy",
    };
    let mut value = json!({
        "missionId":chain.mission_id, "baseSha":chain.base_sha, "planSha256":plan,
        "log":{"eventCount":log.events.len(), "h":log.last_hash, "verification":verification,
            "chainedFrom":log.chained_from, "authenticatedFrom":log.authenticated_from},
        "mergeGates":merge_gates(chain), "redactionFingerprints":fingerprints,
    });
    value["decisions"] = Value::Array(decisions);
    value["sessions"] = Value::Array(sessions);
    value["results"] = Value::Array(results);
    Ok(value)
}

pub(super) fn serialize(
    git: &Subjects,
    manifest: &EvidenceManifest,
    chain: &ProvenanceChain,
    log: &BundleLog,
) -> anyhow::Result<Vec<u8>> {
    let mut subjects = vec![
        json!({"name":"mission-head","digest":{"gitCommit":git.head}}),
        json!({"name":"mission-tree","digest":{"gitTree":git.tree}}),
    ];
    if let Some(merge) = &git.merge {
        subjects.push(json!({"name":"merge","digest":{"gitCommit":merge}}));
    }
    subjects.push(
        json!({"name":MANIFEST_FILE,"digest":{"sha256":sha256_hex(&to_json_bytes(manifest)?)}}),
    );
    let mut predicate = predicate(log, chain)?;
    predicate["headSource"] = json!(git.source);
    predicate["mergeCommit"] = json!(git.merge);
    // Keep references by index. Unresolved source strings can be hostile
    // or absolute paths. The referenced manifest remains authoritative.
    predicate["entries"] = Value::Array(
        manifest
            .entries
            .iter()
            .enumerate()
            .map(|(index, e)| {
                json!({
                    "index":index, "path":e.path, "sha256":e.sha256, "status":e.status,
                })
            })
            .collect(),
    );
    let mut statement = json!({"_type":TYPE, "predicateType":PREDICATE, "subject":subjects});
    statement["predicate"] = predicate;
    statement.sort_all_objects();
    to_json_bytes(&statement)
}
