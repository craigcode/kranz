//! Real, local Git objects and exported bytes. No network or model calls.
use super::*;
use crate::approval::{ApprovalSource, PlanApproval};
use crate::event_log::seal_events;
use crate::events::Event;
use crate::live_permission::Actor;
use crate::types::{BackendKind, ExecutorTier};
use serde_json::{json, Value};
use std::fs;

fn git(root: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=Tester",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn repo(root: &Path) -> (String, String) {
    git(root, &["init", "-b", "main"]);
    git(root, &["commit", "--allow-empty", "-m", "base"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    git(root, &["checkout", "-b", "kranz/mission-x"]);
    fs::write(root.join("feature"), "delivered").unwrap();
    git(root, &["add", "feature"]);
    git(root, &["commit", "-m", "deliver"]);
    let head = git(root, &["rev-parse", "HEAD"]);
    git(root, &["checkout", "main"]);
    (base, head)
}

fn pin(head: &str) -> EventKind {
    EventKind::OrchestratorDecision {
        summary: format!("{}{head}", crate::merge::VALIDATED_TIP_DECISION),
        detail: None,
        consumed_user_messages: Some(0),
    }
}

fn completion(id: &str, worker: bool) -> EventKind {
    EventKind::WorkerCompleted {
        resource_evidence: None,
        run_id: id.into(),
        result: RunResult::Pass,
        cost_usd: None,
        tokens: TokenUsage::default(),
        report: worker.then(|| {
            serde_json::from_value(json!({"result":"pass","summary":"private narrative"})).unwrap()
        }),
    }
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn in_toto_statement_binds_git_manifest_log_and_producers() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let (base, head) = repo(root);
    let tree = git(root, &["rev-parse", &format!("{head}^{{tree}}")]);
    git(root, &["merge", "--no-ff", "-m", "integrate", &head]);
    let merge = git(root, &["rev-parse", "HEAD"]);
    // Even with a deleted branch, a moved base and a replacement commit,
    // the original head and tree must describe exactly the pinned bytes.
    git(root, &["branch", "-d", "kranz/mission-x"]);
    git(root, &["commit", "--allow-empty", "-m", "later base"]);
    git(root, &["replace", &head, &base]);
    let redaction_sample = concat!("sk-", "ant-", "F00barBazQuux9_7");
    let fingerprint = crate::scrub::scan_text(redaction_sample)[0]
        .fingerprint
        .clone();
    let mut kinds = vec![
        created(),
        EventKind::PlanApproved {
            approval: Some(PlanApproval {
                source: ApprovalSource::Slack,
                actor: Actor::SlackUser("private-principal".into()),
            }),
            base_sha: Some(base.clone()),
            plan: sample_plan(),
        },
        EventKind::GrantApproved {
            kind: GrantKind::Command,
            command: "private command".into(),
        },
        EventKind::WorkerEscalated {
            run_id: "w".into(),
            feature_id: "feature".into(),
            from: ExecutorTier::Local,
            to: ExecutorTier::Frontier,
            reason: "private narrative".into(),
        },
        worker_spawned("w", Role::Worker, "local"),
        completion("w", true),
        EventKind::ContractCommandResult {
            milestone_id: "ms".into(),
            result: serde_json::from_value(json!({
                "assertionId":"test","stage":"validation","passed":false,"exitCode":2,
                "stdoutTail":root.display().to_string(),
            }))
            .unwrap(),
        },
    ];
    for (id, role) in [
        ("s", Role::ValidatorScrutiny),
        ("f", Role::ValidatorFunctional),
    ] {
        let mut spawn = worker_spawned(id, role, "sonnet");
        if let EventKind::WorkerSpawned {
            backend,
            milestone_id,
            ..
        } = &mut spawn
        {
            *backend = Some(BackendKind::Claude);
            *milestone_id = Some("ms".into());
        }
        kinds.extend([spawn, completion(id, false)]);
    }
    kinds.extend([
        EventKind::ValidationFinding {
            run_id: "f".into(),
            milestone_id: "ms".into(),
            finding: serde_json::from_value(json!({
                "subject":"test","severity":"major","evidence":"private narrative"
            }))
            .unwrap(),
        },
        EventKind::ValidationConfirm {
            milestone_id: "ms".into(),
            local_run_id: "local".into(),
            confirm_run_id: "f".into(),
            confirmed: vec![],
            disagreements: vec![],
            judgment_opportunity: true,
        },
        EventKind::OrchestratorDecision {
            summary: "waived 1 finding(s): private subject".into(),
            detail: Some("private reason".into()),
            consumed_user_messages: Some(0),
        },
        EventKind::UserMessage {
            text: format!("example {redaction_sample}"),
            interrupt: false,
        },
        pin(&head),
        EventKind::MissionCompleted {},
    ]);
    let paths = seed_mission(root, "m-1", kinds);
    fs::write(
        paths.mission_dir().join("plan.json"),
        "edited outside the log",
    )
    .unwrap();
    let a = root.join("a");
    let b = root.join("b");
    let outcome = export_evidence_bundle(root, "m-1", &a).unwrap();
    assert_eq!(outcome.statement_status, WITH_STATEMENT);
    export_evidence_bundle(root, "m-1", &b).unwrap();
    let bytes = fs::read(a.join(STATEMENT_FILE)).unwrap();
    assert_eq!(bytes, fs::read(b.join(STATEMENT_FILE)).unwrap());
    for private in [
        redaction_sample,
        "private-principal",
        "private command",
        "private narrative",
        "private reason",
        "private subject",
        root.to_str().unwrap(),
    ] {
        assert!(!String::from_utf8_lossy(&bytes).contains(private));
    }
    let statement: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(statement["_type"], "https://in-toto.io/Statement/v1");
    assert_eq!(
        statement["predicateType"],
        "https://github.com/craigcode/kranz/attestation/mission/v0.1"
    );
    assert_eq!(
        statement["subject"],
        json!([
            {"name":"mission-head","digest":{"gitCommit":head}},
            {"name":"mission-tree","digest":{"gitTree":tree}},
            {"name":"merge","digest":{"gitCommit":merge}},
            {"name":"manifest.json","digest":{"sha256":sha256_hex(&fs::read(a.join(MANIFEST_FILE)).unwrap())}},
        ])
    );
    let pred = &statement["predicate"];
    let schema: Value = serde_json::from_str(include_str!(
        "../../../schemas/mission-statement.v0.1.schema.json"
    ))
    .unwrap();
    assert_eq!(
        statement["predicateType"],
        schema["properties"]["predicateType"]["const"]
    );
    for field in schema["$defs"]["predicate"]["required"].as_array().unwrap() {
        assert!(
            pred.get(field.as_str().unwrap()).is_some(),
            "missing {field}"
        );
    }
    assert_eq!(pred["baseSha"], base);
    assert_eq!(
        pred["planSha256"],
        sha256_hex(&serde_json::to_vec(&sample_plan()).unwrap())
    );
    assert_eq!(pred["headSource"], "validated-tip");
    assert_eq!(pred["redactionFingerprints"], json!([fingerprint]));
    assert_eq!(pred["log"]["verification"], "sealed");
    let log = fs::read_to_string(a.join(LOG_FILE)).unwrap();
    let last: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    assert_eq!(pred["log"]["h"], last["h"]);
    assert_eq!(pred["log"]["eventCount"], log.lines().count());
    assert_eq!(pred["decisions"][0]["source"], "slack");
    assert_eq!(pred["decisions"][0]["actorClass"], "slack-user");
    assert_eq!(pred["decisions"][1]["type"], "grant.approved");
    assert_eq!(pred["decisions"][2]["type"], "worker.escalated");
    assert_eq!(pred["decisions"][2]["seq"], 4);
    assert_eq!(pred["decisions"].as_array().unwrap().len(), 4);
    assert_eq!(pred["decisions"][3]["waivedFindings"], 1);
    assert_eq!(pred["decisions"][3]["source"], "orchestrator");
    assert_eq!(pred["decisions"][3]["actorClass"], Value::Null);
    assert_eq!(pred["sessions"][0]["backend"], Value::Null);
    assert_eq!(pred["sessions"][1]["backend"], "claude");
    assert_eq!(pred["sessions"][1]["sessionId"], "sess-s");
    let rows = &pred["results"];
    assert_eq!(rows[0]["producer"], "worker");
    assert_eq!(rows[0]["verdict"], "pass");
    assert_eq!(rows[1]["producer"], "engine");
    assert_eq!(rows[1]["verdict"], "fail");
    assert_eq!(rows[1]["exitCode"], 2);
    assert_eq!(rows[2]["role"], "validator-scrutiny");
    assert_eq!(rows[3]["role"], "validator-functional");
    assert_eq!(rows[3]["milestoneId"], "ms");
    assert_eq!(rows[3]["runResult"], "pass");
    assert_eq!(rows[3]["verdict"], Value::Null);
    assert_eq!(rows[4]["producer"], "validator");
    assert_eq!(rows[4]["verdict"], "finding");
    assert_eq!(rows[5]["judgmentOpportunity"], true);
    assert_eq!(rows[5]["verdict"], Value::Null);
    assert_eq!(pred["mergeGates"], Value::Null);
    let manifest = read_json(&a.join(MANIFEST_FILE));
    let entries = pred["entries"].as_array().unwrap();
    assert_eq!(entries.len(), manifest["entries"].as_array().unwrap().len());
    assert!(entries.iter().any(|e| e["status"] == "unresolved"));
    for (index, entry) in entries.iter().enumerate() {
        assert_eq!(entry["index"], index);
        assert_eq!(entry["path"], manifest["entries"][index]["path"]);
        assert_eq!(entry["sha256"], manifest["entries"][index]["sha256"]);
        if let Some(path) = entry["path"].as_str() {
            assert_ne!(path, STATEMENT_FILE);
            assert_eq!(
                entry["sha256"],
                sha256_hex(&fs::read(a.join(path)).unwrap())
            );
        } else {
            assert_eq!(entry["status"], "unresolved");
            assert_eq!(entry["sha256"], Value::Null);
        }
    }
}

#[test]
fn in_toto_statement_legacy_chain_only_partial_and_missing_fields() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let (base, head) = repo(root);
    git(root, &["tag", "kranz/mission-x", &base]);
    let paths = MissionPaths::new(root, "m-1");
    fs::create_dir_all(paths.mission_dir()).unwrap();
    let mut events: Vec<Event> = [
        created(),
        EventKind::PlanApproved {
            plan: sample_plan(),
            base_sha: None,
            approval: None,
        },
        worker_spawned("r", Role::Worker, "model-a"),
        EventKind::ContractCommandResult {
            milestone_id: "ms".into(),
            result: serde_json::from_value(json!({"assertionId":"a","stage":"validation"}))
                .unwrap(),
        },
        EventKind::GrantApproved {
            kind: GrantKind::Command,
            command: "command".into(),
        },
        EventKind::GrantDenied {
            kind: GrantKind::Command,
            command: "other".into(),
            reason: "declined".into(),
        },
        EventKind::ValidationConfirm {
            milestone_id: "m".into(),
            local_run_id: "l".into(),
            confirm_run_id: "c".into(),
            confirmed: vec![],
            disagreements: vec![],
            judgment_opportunity: false,
        },
    ]
    .into_iter()
    .enumerate()
    .map(|(i, kind)| Event {
        kind,
        seq: (i + 1) as u64,
        mission_id: "m-1".into(),
        ts: "2026-12-27T10:00:00Z".parse().unwrap(),
    })
    .collect();
    let legacy: Vec<_> = events
        .iter()
        .map(|e| serde_json::to_string(e).unwrap())
        .collect();
    let mut old_lines = legacy.clone();
    for (index, key) in [(4, "kind"), (6, "judgmentOpportunity")] {
        let mut event: Value = serde_json::from_str(&old_lines[index]).unwrap();
        event["payload"]
            .as_object_mut()
            .unwrap()
            .remove(key)
            .unwrap();
        old_lines[index] = event.to_string();
    }
    let unchained = old_lines.join("\n").replace("\"passed\":false,", "");
    let export = |name: &str, log: &str| {
        fs::write(paths.events_file(), log).unwrap();
        let out = root.join(name);
        export_evidence_bundle(root, "m-1", &out).unwrap();
        read_json(&out.join(STATEMENT_FILE))
    };
    let old = export("old", &unchained);
    assert_eq!(old["subject"][0]["digest"]["gitCommit"], head);
    let old = &old["predicate"];
    assert_eq!(old["headSource"], "local-branch");
    assert_eq!(old["log"]["verification"], "legacy");
    assert_eq!(old["log"]["h"], Value::Null);
    assert_eq!(old["baseSha"], Value::Null);
    assert_eq!(old["decisions"][0]["actorClass"], Value::Null);
    assert_eq!(old["decisions"][0]["source"], Value::Null);
    assert_eq!(old["sessions"][0]["backend"], Value::Null);
    assert_eq!(old["results"][0]["verdict"], Value::Null);
    assert_eq!(old["results"][1]["judgmentOpportunity"], Value::Null);
    assert_eq!(old["decisions"][1]["grantKind"], Value::Null);
    assert_eq!(old["decisions"][2]["grantKind"], json!(GrantKind::Command));
    let partial = format!(
        "{}\n{}",
        legacy[0],
        seal_events(&events[1..], None).unwrap()
    );
    let mixed = export("mixed", &partial);
    assert_eq!(mixed["predicate"]["log"]["verification"], "legacy");
    assert_eq!(mixed["predicate"]["log"]["chainedFrom"], 2);
    let chained = seal_events(&events, None).unwrap();
    let a = export("chain", &chained);
    assert_eq!(a["predicate"]["log"]["verification"], "chain-only");
    let imported = export(
        "imported",
        &seal_events(&events, Some(b"synthetic imported key")).unwrap(),
    );
    assert_eq!(imported["predicate"]["log"]["verification"], "chain-only");
    if let EventKind::WorkerSpawned { model, .. } = &mut events[2].kind {
        *model = "model-b".into();
    }
    let b = export("changed", &seal_events(&events, None).unwrap());
    assert_ne!(a["predicate"]["log"]["h"], b["predicate"]["log"]["h"]);
    assert_ne!(a, b);
    fs::write(paths.events_file(), chained.replace("model-a", "model-b")).unwrap();
    assert!(export_evidence_bundle(root, "m-1", &root.join("tamper")).is_err());
}

#[test]
fn in_toto_statement_no_commit_or_invalid_pin_never_substitutes_head() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let check = |name: &str, kinds| {
        seed_mission(root, name, kinds);
        let out = root.join(name);
        let outcome = export_evidence_bundle(root, name, &out).unwrap();
        assert_eq!(outcome.statement_status, NO_COMMIT);
        assert!(!out.join(STATEMENT_FILE).exists());
        assert!(fs::read_to_string(out.join(SUMMARY_FILE))
            .unwrap()
            .contains(NO_COMMIT));
    };
    check("m-0", vec![created()]);
    let (base, head) = repo(root);
    check("m-1", vec![created(), pin(&"f".repeat(40))]);
    check("m-2", vec![created(), pin("HEAD~1")]);
    check(
        "m-3",
        vec![
            created(),
            EventKind::PlanApproved {
                plan: sample_plan(),
                base_sha: Some(base.clone()),
                approval: None,
            },
            pin(&base),
        ],
    );
    let mut invalid = created();
    if let EventKind::MissionCreated { mission_branch, .. } = &mut invalid {
        *mission_branch = "kranz/mission-x~0".into();
    }
    check("m-4", vec![invalid]);
    check("m-5", vec![created(), pin(&head.replace(&head[..2], "--"))]);
    fs::copy(
        MissionPaths::new(root, "m-1").events_file(),
        MissionPaths::new(root, "m-2").events_file(),
    )
    .unwrap();
    assert!(assemble_evidence_bundle(root, "m-2").is_err());
}

#[test]
fn in_toto_statement_merge_checks_keep_verdict_and_disposition_distinct() {
    use crate::gate_evaluation::lifecycle::{Finished, Outcome, Policy, Requested};
    use crate::gate_evaluation::protocol::{Digest, Request, SuccessResponse};
    use crate::pack::evaluator::{Enforcement, Kind};
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let (_, head) = repo(root);
    let mut request = Request::from_bytes(include_bytes!(
        "../../../schemas/fixtures/gate-v1/merge/request.json"
    ))
    .unwrap();
    let policy = Policy {
        kind: Kind::Judgment,
        enforcement: Enforcement::Blocking,
        mission_policy_digest: Digest::of(b"policy"),
        mechanical_prerequisites_passed: true,
    };
    request.params.binding.policy_digest = policy.digest();
    let mut response: SuccessResponse = serde_json::from_str(include_str!(
        "../../../schemas/fixtures/gate-v1/merge/fail.json"
    ))
    .unwrap();
    response.result.binding = request.params.binding.clone();
    use crate::gate_evaluation::lifecycle::{Consent, Disposition, Resolution};
    let attempt_id = request.params.attempt_id.clone();
    let resolution = Resolution {
        id: crate::gate_evaluation::protocol::Id::try_from("decision".to_string()).unwrap(),
        attempt_id: request.params.attempt_id.clone(),
        binding: request.params.binding.clone(),
        disposition: Disposition::Block,
        rationale: "failed review".into(),
        consent: Some(Consent {
            actor: Actor::SlackUser("Uprivate-fixture".into()),
            allow: true,
            reference: "merge approval".into(),
        }),
    };
    let kinds = vec![
        created(),
        pin(&head),
        EventKind::MissionCompleted {},
        EventKind::GateEvaluationRequested {
            evaluation: Box::new(Requested {
                request,
                policy,
                retained_inputs: vec![],
                permission_request_id: None,
            }),
        },
        EventKind::GateEvaluationFinished {
            evaluation: Box::new(Finished {
                attempt_id: response.id,
                exit_code: Some(0),
                cleanup_confirmed: true,
                artifacts: vec![],
                outcome: Outcome::Evaluated {
                    result: Box::new(response.result),
                    raw_stdout_digest: Digest::of(b"fixture"),
                },
            }),
        },
    ];
    // This attempted check refers to a different candidate. Its judgment
    // belongs to the attempt, never to the mission head or a landed merge.
    let paths = MissionPaths::new(root, "m-fixture");
    fs::create_dir_all(paths.mission_dir()).unwrap();
    let events: Vec<_> = kinds
        .into_iter()
        .enumerate()
        .map(|(i, kind)| Event {
            mission_id: "m-fixture".into(),
            seq: i as u64 + 1,
            kind,
            ts: "2026-12-27T10:00:00Z".parse().unwrap(),
        })
        .collect();
    fs::write(paths.events_file(), seal_events(&events, None).unwrap()).unwrap();
    let out = root.join("out");
    export_evidence_bundle(root, "m-fixture", &out).unwrap();
    let statement = read_json(&out.join(STATEMENT_FILE));
    let pred = &statement["predicate"];
    assert_eq!(pred["mergeCommit"], Value::Null);
    assert_eq!(pred["mergeGates"][0]["candidateCommit"], "2".repeat(40));
    assert_eq!(pred["mergeGates"][0]["verdict"], "fail");
    assert_eq!(pred["mergeGates"][0]["disposition"], Value::Null);
    assert_eq!(pred["mergeGates"][0]["consumed"], false);
    assert_eq!(pred["mergeGates"][0]["closed"], false);

    // A nested external gate consent must not reintroduce a Slack account
    // into the derived files. The source event remains intact.
    let mut events = events;
    events.push(Event {
        mission_id: "m-fixture".into(),
        seq: events.len() as u64 + 1,
        kind: EventKind::GateResolutionRecorded { resolution },
        ts: "2026-12-27T10:00:01Z".parse().unwrap(),
    });
    fs::write(paths.events_file(), seal_events(&events, None).unwrap()).unwrap();
    let out = root.join("resolved");
    export_evidence_bundle(root, "m-fixture", &out).unwrap();
    let chain =
        crate::provenance::provenance_chain(&paths.mission_dir(), "m-fixture", &events).unwrap();
    let chain_json = serde_json::to_value(&chain).unwrap();
    assert_eq!(chain_json, read_json(&out.join(CHAIN_FILE)));
    assert_eq!(
        chain_json["gateEvaluations"][0]["resolution"]["consent"]["actor"]["kind"],
        "slack-user"
    );
    for file in [
        CHAIN_FILE,
        STATEMENT_FILE,
        SUMMARY_FILE,
        COST_FILE,
        ESCALATIONS_FILE,
    ] {
        assert!(!fs::read_to_string(out.join(file))
            .unwrap()
            .contains("Uprivate-fixture"));
    }
    assert!(fs::read_to_string(out.join("events.jsonl"))
        .unwrap()
        .contains("Uprivate-fixture"));

    // A retired attempt must not read as one still waiting.
    events.push(Event {
        mission_id: "m-fixture".into(),
        seq: events.len() as u64 + 1,
        kind: EventKind::GateEvaluationClosed {
            attempt_id,
            reason: "superseded".into(),
        },
        ts: "2026-12-27T10:00:02Z".parse().unwrap(),
    });
    fs::write(paths.events_file(), seal_events(&events, None).unwrap()).unwrap();
    let out = root.join("closed");
    export_evidence_bundle(root, "m-fixture", &out).unwrap();
    let statement = read_json(&out.join(STATEMENT_FILE));
    let gate = &statement["predicate"]["mergeGates"][0];
    assert_eq!(gate["closed"], true);
    assert_eq!(gate["consumed"], false);

    // The export above passed the schema check. These would not have.
    use crate::evidence_bundle::statement::schema_violations;
    schema_violations(&statement).unwrap();
    for (pointer, bad) in [
        ("/predicate/baseSha", json!("A".repeat(40))),
        ("/predicate/log/authenticatedFrom", json!(0)),
        ("/predicate/mergeGates/0/closed", json!("no")),
        ("/predicate/headSource", json!("guess")),
    ] {
        let mut broken = statement.clone();
        *broken.pointer_mut(pointer).expect(pointer) = bad;
        let error = schema_violations(&broken).unwrap_err().to_string();
        assert!(error.contains(pointer), "{pointer}: {error}");
    }
}

#[test]
fn in_toto_statement_ambiguous_or_indirect_merge_is_unavailable() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let (base, head) = repo(root);
    let tree = git(root, &["rev-parse", &format!("{head}^{{tree}}")]);
    let merge = |first: &str, second: &str| {
        git(
            root,
            &[
                "commit-tree",
                &tree,
                "-m",
                "integration",
                "-p",
                first,
                "-p",
                second,
            ],
        )
    };
    let git_repo = crate::git_ops::GitRepo::open(root).unwrap();
    let first = merge(&base, &head);
    let repeated = merge(&first, &head);
    git(root, &["update-ref", "refs/heads/main", &repeated]);
    assert_eq!(git_repo.evidence_merge(&head, "main"), None);
    let indirect = merge(&base, &first);
    git(root, &["update-ref", "refs/heads/main", &indirect]);
    assert_eq!(git_repo.evidence_merge(&head, "main"), None);
}

/// A consultation reply is model prose. Its first line must never read as
/// the engine's tip pin or waiver marker (2026-12-31 audit H2).
#[test]
fn in_toto_statement_ignores_markers_in_consultation_prose() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let (base, head) = repo(root);
    let prose = |summary: String| EventKind::OrchestratorDecision {
        summary,
        detail: Some("model reply".into()),
        consumed_user_messages: Some(1),
    };
    seed_mission(
        root,
        "m-prose",
        vec![
            created(),
            EventKind::PlanApproved {
                plan: sample_plan(),
                base_sha: Some(base.clone()),
                approval: None,
            },
            prose(format!("{}{base}", crate::merge::VALIDATED_TIP_DECISION)),
            prose("waived 3 finding(s): a-1, a-2, a-3".into()),
            prose(format!(
                "{}not-a-commit",
                crate::merge::VALIDATED_TIP_DECISION
            )),
        ],
    );
    let out = root.join("m-prose");
    export_evidence_bundle(root, "m-prose", &out).unwrap();
    let statement = read_json(&out.join(STATEMENT_FILE));
    let pred = &statement["predicate"];
    assert_eq!(pred["headSource"], "local-branch");
    assert_eq!(statement["subject"][0]["digest"]["gitCommit"], head);
    assert!(pred["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .all(|row| row.get("waivedFindings").is_none()));
}

/// A recorded waiver or attestation is only authority while it binds the
/// standing pin, comes from a human surface and has not expired
/// (2026-12-31 audit H4).
#[test]
fn in_toto_statement_projects_only_binding_standards_decisions() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let (base, _) = repo(root);
    let rule = |id: &str, waivable: bool, checker: Option<&str>| {
        json!({"id": id, "revision": 2, "rfc": "RFC-1", "level": "must",
            "effectiveStatus": "enforced", "statement": "s", "waivable": waivable,
            "checker": checker})
    };
    let mut plan = sample_plan();
    plan.standards_manifest = Some(Box::new(
        serde_json::from_value(json!({
            "packName": "pack", "packDir": "pack", "standardsRoot": "standards",
            "digest": "d".repeat(64), "source": "repo-tracked",
            "rules": [rule("R-waivable", true, None), rule("R-fixed", false, None),
                rule("R-manual", true, Some("manual-attestation"))],
        }))
        .unwrap(),
    ));
    let waiver = |rule: &str, approval_seq: u64, surface: &str, approver: &str, expires: &str| {
        EventKind::StandardsWaiverApproved {
            rule_id: rule.into(),
            rule_revision: 2,
            manifest_digest: "d".repeat(64),
            approval_seq,
            finding_fingerprint: "f".repeat(64),
            paths: vec![],
            diff_digest: "0".repeat(64),
            reason: "private reason".into(),
            approver: approver.into(),
            surface: surface.into(),
            expires_at: expires.parse().unwrap(),
        }
    };
    let attestation = |rule: &str, surface: &str| EventKind::StandardsAttestationApproved {
        rule_id: rule.into(),
        rule_revision: 2,
        manifest_digest: "d".repeat(64),
        approval_seq: 2,
        paths: vec![],
        diff_digest: "0".repeat(64),
        reason: "private reason".into(),
        approver: "local-operator".into(),
        surface: surface.into(),
    };
    let (live, past) = ("2999-01-01T00:00:00Z", "2000-01-01T00:00:00Z");
    seed_mission(
        root,
        "m-waivers",
        vec![
            created(),
            EventKind::PlanApproved {
                plan,
                base_sha: Some(base),
                approval: None,
            },
            waiver("R-waivable", 2, "cli", "local-operator", live), // seq 3: binds
            waiver("R-waivable", 2, "model", "local-operator", live),
            waiver("R-waivable", 2, "cli", " ", live),
            waiver("R-waivable", 2, "cli", "local-operator", past),
            waiver("R-waivable", 0, "cli", "local-operator", live),
            waiver("R-fixed", 2, "cli", "local-operator", live),
            waiver("R-unknown", 2, "cli", "local-operator", live),
            attestation("R-manual", "rest"), // seq 10: binds
            attestation("R-manual", "model"),
            attestation("R-waivable", "cli"),
        ],
    );
    let out = root.join("m-waivers");
    export_evidence_bundle(root, "m-waivers", &out).unwrap();
    let pred = &read_json(&out.join(STATEMENT_FILE))["predicate"];
    let rows: Vec<(u64, &str)> = pred["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row.get("ruleId").is_some())
        .map(|row| (row["seq"].as_u64().unwrap(), row["type"].as_str().unwrap()))
        .collect();
    assert_eq!(
        rows,
        [
            (3, "standards.waiver.approved"),
            (10, "standards.attestation.approved")
        ]
    );
}

fn kind(value: Value) -> EventKind {
    serde_json::from_value(value).unwrap()
}

/// A later `plan.approved` is not applied by the reducer, so it must not
/// move the base, the plan digest or the decision list. Engine lifts are
/// labelled, and a result with no known producer is kept (2026-12-31 audit
/// M1, M3, M5, M6).
#[test]
fn in_toto_statement_keeps_the_effective_approval_and_unattributed_results() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let (base, head) = repo(root);
    let finding = |run: &str| EventKind::ValidationFinding {
        run_id: run.into(),
        milestone_id: "ms".into(),
        finding: serde_json::from_value(json!({
            "subject":"test","severity":"major","evidence":"e"
        }))
        .unwrap(),
    };
    let mut late = sample_plan();
    late.goal = "replaced".into();
    let unblocked = |reason: &str| {
        kind(json!({"type":"milestone.unblocked","payload":{"milestoneId":"ms","reason":reason}}))
    };
    seed_mission(
        root,
        "m-late",
        vec![
            created(),
            EventKind::PlanApproved {
                plan: sample_plan(),
                base_sha: Some(base.to_ascii_uppercase()),
                approval: None,
            },
            unblocked(crate::workspace_gate::GATE_LIFT_REASON),
            unblocked("user skipped findings"),
            finding("never-spawned"),
            completion("never-spawned", true),
            worker_spawned(crate::reducer::ENGINE_RUN_ID, Role::Worker, "sonnet"),
            worker_spawned(crate::reducer::ENGINE_RUN_ID, Role::Worker, "sonnet"),
            finding(crate::reducer::ENGINE_RUN_ID),
            EventKind::PlanApproved {
                plan: late,
                base_sha: None,
                approval: None,
            },
            pin(&head),
        ],
    );
    let out = root.join("m-late");
    export_evidence_bundle(root, "m-late", &out).unwrap();
    let statement = read_json(&out.join(STATEMENT_FILE));
    let pred = &statement["predicate"];
    assert_eq!(pred["baseSha"], json!(base));
    let rows = |name: &str| pred[name].as_array().unwrap().clone();
    let decisions = rows("decisions");
    let approvals: Vec<_> = decisions
        .iter()
        .filter(|row| row["type"] == "plan.approved")
        .collect();
    assert_eq!(approvals.len(), 1);
    assert_eq!(approvals[0]["seq"], 2);
    assert_eq!(pred["planSha256"], approvals[0]["planSha256"]);
    let lifts: Vec<_> = decisions
        .iter()
        .filter(|row| row["type"] == "milestone.unblocked")
        .map(|row| (row["source"].clone(), row["actorClass"].clone()))
        .collect();
    assert_eq!(
        lifts,
        [
            (json!("engine"), json!("engine")),
            (Value::Null, Value::Null)
        ]
    );
    let producers: Vec<_> = rows("results")
        .iter()
        .map(|row| (row["seq"].as_u64().unwrap(), row["producer"].clone()))
        .collect();
    assert_eq!(
        producers,
        [
            (5, json!("unknown")),
            (6, json!("unknown")),
            (9, json!("unknown"))
        ]
    );
}

/// `current_branch` records `heads/<name>` when a tag shares the name
/// (2026-12-31 audit M4).
#[test]
fn in_toto_statement_resolves_a_branch_recorded_with_its_heads_prefix() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let (base, head) = repo(root);
    let mut created = created();
    if let EventKind::MissionCreated {
        mission_branch,
        base_branch,
        ..
    } = &mut created
    {
        *mission_branch = "heads/kranz/mission-x".into();
        *base_branch = "heads/main".into();
    }
    seed_mission(
        root,
        "m-heads",
        vec![
            created.clone(),
            EventKind::PlanApproved {
                plan: sample_plan(),
                base_sha: Some(base),
                approval: None,
            },
        ],
    );
    let out = root.join("m-heads");
    export_evidence_bundle(root, "m-heads", &out).unwrap();
    let statement = read_json(&out.join(STATEMENT_FILE));
    assert_eq!(statement["subject"][0]["digest"]["gitCommit"], head);
    // The same branch under two spellings is still no delivered commit.
    if let EventKind::MissionCreated { base_branch, .. } = &mut created {
        *base_branch = "kranz/mission-x".into();
    }
    seed_mission(root, "m-same", vec![created]);
    let out = root.join("m-same");
    let outcome = export_evidence_bundle(root, "m-same", &out).unwrap();
    assert_eq!(outcome.statement_status, NO_COMMIT);
}

/// A resolution with no request behind it is not a recorded decision
/// (2026-12-31 audit M1).
#[test]
fn in_toto_statement_refuses_an_orphan_permission_resolution() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    repo(root);
    seed_mission(
        root,
        "m-orphan",
        vec![
            created(),
            kind(
                json!({"type":"permission.resolved","payload":{"resolution":{
                    "requestId":"r-1","bindingDigest":"d","allow":true,
                    "actor":{"kind":"policy"},"reason":"",
                }}}),
            ),
        ],
    );
    assert!(export_evidence_bundle(root, "m-orphan", &root.join("m-orphan")).is_err());
}
