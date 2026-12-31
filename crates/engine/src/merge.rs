//! Gated merge orchestration (roadmap M6): a human-triggered Merge action
//! that refuses on a dirty tracked tree, runs the repo's tracked gate suite,
//! and advances the base to an exact, gate-tested integration commit only on
//! green — never pushing.
//!
//! `merge_mission` ties together three primitives that each already carry
//! their own safety contract: [`GitRepo::is_clean_tracked`] (refuse dirty),
//! [`crate::merge_gate::MergeSuiteGate`] (refuse on a failing gate, base
//! untouched — the suite runs through the [`crate::gate`] interface), and
//! [`GitRepo::merge_no_ff`] (clean-abort on conflict). The
//! merge and gates run in a detached scratch worktree; the primary base only
//! fast-forwards to that exact tested commit. Every git command on this path
//! runs via [`GitRepo::with_hooks_disabled`], so mission-planted
//! `.git/hooks/*` never execute with the server's environment. This module
//! never calls [`GitRepo::push_mission_branch`] or any other push.

mod external;

use crate::error::Result;
use crate::gate::{Gate, GateVerdict};
use crate::git_ops::{with_kranz_trailers, GitRepo, KranzCommitMetadata, MergeOutcome};
use crate::merge_gate::{parse_gate_suite, MergeSuiteGate, MERGE_GATES_PATH};
use crate::scrub::{self, SecretFinding};
use std::path::Path;

/// Number of merge commits on the live base after the mission's pinned base
/// before the merge response flags likely sibling-merge semantic drift.
pub const STALE_BASE_MERGE_THRESHOLD: usize = 1;

/// Outcome of a gated merge attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeReport {
    /// The tracked working tree was dirty; no gates ran and base is untouched.
    RefusedDirtyTree,
    /// A gate failed; later gates and the merge itself never ran. Base is
    /// untouched.
    GateFailed {
        /// The failing gate's command string.
        gate: String,
        /// That gate's verbatim captured output.
        output: String,
    },
    /// The live base branch has no valid tracked merge-gate suite. Nothing
    /// ran and base is untouched; this fails closed instead of silently
    /// treating an empty suite as green.
    GateConfigInvalid { detail: String },
    /// The mission branch diff contains an unwaived secret finding. Base is
    /// untouched and no other gates ran.
    SecretScanFailed { findings: Vec<SecretFinding> },
    /// The merge conflicted and was rolled back (working tree left clean).
    Conflict {
        /// Conflicting paths git named (best-effort; may be empty).
        files: Vec<String>,
    },
    /// Git refused the merge before it ever started (no `MERGE_HEAD`), e.g. a
    /// divergent untracked file at a path the merge would overwrite. Base is
    /// untouched and nothing was aborted (there was no merge in progress).
    RefusedPreMerge {
        /// Git's verbatim refusal text.
        detail: String,
    },
    /// The base branch's merge policy (the gate suite or the secret allowlist)
    /// is not what it was at the commit pinned when the plan was approved,
    /// and the caller did not accept the current policy by its digest. Both
    /// files are read from the LIVE base, a ref a checkout-mode worker can
    /// move, so a change nobody acknowledged is refused before anything runs.
    /// Retrying with `policy_digest` as the accepted policy proceeds. Base is
    /// untouched.
    BasePolicyChanged {
        /// The policy files whose bytes differ between the two commits.
        files: Vec<String>,
        /// Digest of the live base's policy: what an acceptance must echo.
        policy_digest: String,
        /// The commit pinned at plan approval.
        base_sha: String,
        /// The live base tip the changed policy was read from.
        live_base: String,
    },
    /// The live base's applicable ENFORCED Flight Rules set differs from the
    /// mission's approved pin (KRZ-342, design D-E): policy moved under the
    /// mission. The merge is refused before the gate suite runs — neither
    /// grandfather-skipping current policy nor silently applying new policy
    /// to an old consent artifact — and the caller records
    /// `standards.drifted`. Base is untouched.
    StandardsDrifted {
        /// The digest pinned at approval.
        approved_digest: String,
        /// The digest resolved from the live base (`None`: the live base no
        /// longer yields a readable standards manifest at all).
        current_digest: Option<String>,
        /// Id-level change lines for the applicable enforced set.
        changed_rules: Vec<String>,
    },
    /// An applicable enforced MUST could not produce a current authoritative
    /// merge verdict. Deterministic checkers run against the exact scratch
    /// integration tree; contextual/manual checkers must carry positive or
    /// exactly-waived final evidence from the completed mission.
    StandardsFailed {
        rule_id: String,
        checker: String,
        output: String,
    },
    /// The mission branch merged cleanly into base with a `--no-ff` commit.
    Merged {
        /// The new merge commit sha, now the tip of `base_branch`.
        commit: String,
        /// Informational warning when the mission's pinned base trails merge
        /// commits already landed on the live base branch.
        stale_base: Option<StaleBaseWarning>,
    },
}

/// The base-owned files that decide whether a mission may merge. Flight Rules
/// policy is not listed: its drift has its own pinned check
/// ([`MergeReport::StandardsDrifted`]).
pub const BASE_POLICY_PATHS: [&str; 2] = [MERGE_GATES_PATH, scrub::SECRET_ALLOWLIST_PATH];

/// Which of [`BASE_POLICY_PATHS`] differ, byte for byte, between two commits.
/// A file present on one side and absent on the other differs.
fn base_policy_changes(repo: &GitRepo, from: &str, to: &str) -> Result<Vec<String>> {
    let mut changed = Vec::new();
    for path in BASE_POLICY_PATHS {
        if repo.show_file(from, path)? != repo.show_file(to, path)? {
            changed.push(path.to_string());
        }
    }
    Ok(changed)
}

/// A digest of the merge policy at `commit`: every [`BASE_POLICY_PATHS`]
/// entry, with its path, whether it exists, and its length bound in, so no
/// two different policies share a digest by concatenation.
pub fn base_policy_digest(repo: &GitRepo, commit: &str) -> Result<String> {
    let mut bytes = Vec::new();
    for path in BASE_POLICY_PATHS {
        bytes.extend_from_slice(path.as_bytes());
        bytes.push(0);
        match repo.show_file(commit, path)? {
            Some(content) => {
                bytes.push(1);
                bytes.extend_from_slice(&(content.len() as u64).to_be_bytes());
                bytes.extend_from_slice(&content);
            }
            None => bytes.push(0),
        }
    }
    Ok(crate::standards_waiver::sha256_hex(&bytes))
}

/// Non-blocking merge-time warning for missions drafted from a stale base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleBaseWarning {
    pub base_sha: String,
    pub live_base: String,
    pub merge_commits_since_base: usize,
}

/// Positive final evidence that may be consumed by merge-only checker forms.
/// Deterministic gates are always re-run against the scratch integration;
/// only an exact human waiver may permit one of those current failures.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StandardsMergeEvidence {
    pub passed: std::collections::BTreeSet<String>,
    waived_final: std::collections::BTreeSet<String>,
    approval_seq: Option<u64>,
    waivers: Vec<crate::standards_waiver::WaiverRecord>,
    attestations: Vec<crate::standards_attestation::AttestationRecord>,
    evaluated_at: Option<crate::timestamp::Timestamp>,
}

impl StandardsMergeEvidence {
    pub fn from_mission_events(
        mission_id: &str,
        pin: Option<&crate::types::StandardsPin>,
        coverage: Option<&crate::standards_coverage::StandardsCoverage>,
        events: &[crate::events::Event],
        now: crate::timestamp::Timestamp,
    ) -> Self {
        let mut evidence = Self::default();
        if let Some(coverage) = coverage {
            for rule in &coverage.rules {
                match rule.disposition {
                    crate::standards_coverage::RuleDisposition::Passed => {
                        evidence.passed.insert(rule.id.clone());
                    }
                    crate::standards_coverage::RuleDisposition::Waived => {
                        evidence.waived_final.insert(rule.id.clone());
                    }
                    _ => {}
                }
            }
        }
        if let Some(pin) = pin {
            evidence.approval_seq = events
                .iter()
                .filter(|event| event.mission_id == mission_id)
                .filter_map(|event| match &event.kind {
                    crate::events::EventKind::PlanApproved { plan, .. }
                        if plan.standards_manifest.as_deref() == Some(pin) =>
                    {
                        Some(event.seq)
                    }
                    _ => None,
                })
                .next_back();
            evidence.waivers = events
                .iter()
                .filter(|event| event.mission_id == mission_id)
                .filter_map(crate::standards_waiver::WaiverRecord::from_event)
                .collect();
            evidence.attestations = events
                .iter()
                .filter(|event| event.mission_id == mission_id)
                .filter_map(crate::standards_attestation::AttestationRecord::from_event)
                .collect();
            evidence.evaluated_at = Some(now);
        }
        evidence
    }

    #[allow(clippy::too_many_arguments)]
    fn current_waiver(
        &self,
        repo: &GitRepo,
        live_base_sha: &str,
        tested_commit: &str,
        integration_paths: &[String],
        pin: &crate::types::StandardsPin,
        rule: &crate::types::PinnedRule,
        finding: Option<&crate::types::Finding>,
    ) -> Result<bool> {
        if !self.waived_final.contains(&rule.id) {
            return Ok(false);
        }
        let (Some(approval_seq), Some(now)) = (self.approval_seq, self.evaluated_at) else {
            return Ok(false);
        };
        let paths = crate::standards_waiver::affected_paths_with_context(
            rule,
            integration_paths,
            &pin.context_paths,
        );
        let diff = if rule.when_paths.is_empty() {
            repo.diff_full(live_base_sha, tested_commit)?
        } else if paths.is_empty() {
            String::new()
        } else {
            repo.diff_range_paths(live_base_sha, tested_commit, &paths)?
        };
        let diff_digest = crate::standards_waiver::sha256_hex(diff.as_bytes());
        let fingerprint = finding.map(|finding| {
            crate::standards_waiver::finding_fingerprint(crate::reducer::ENGINE_RUN_ID, finding)
        });
        Ok(self.waivers.iter().any(|waiver| {
            fingerprint
                .as_ref()
                .is_none_or(|fingerprint| waiver.finding_fingerprint == *fingerprint)
                && crate::standards_waiver::waiver_covers(
                    waiver,
                    rule,
                    pin,
                    approval_seq,
                    &waiver.finding_fingerprint,
                    now,
                )
                && waiver.paths == paths
                && waiver.diff_digest == diff_digest
        }))
    }

    fn current_attestation(
        &self,
        repo: &GitRepo,
        live_base_sha: &str,
        tested_commit: &str,
        integration_paths: &[String],
        pin: &crate::types::StandardsPin,
        rule: &crate::types::PinnedRule,
    ) -> Result<bool> {
        let Some(approval_seq) = self.approval_seq else {
            return Ok(false);
        };
        let paths = crate::standards_waiver::affected_paths_with_context(
            rule,
            integration_paths,
            &pin.context_paths,
        );
        let diff = if rule.when_paths.is_empty() {
            repo.diff_full(live_base_sha, tested_commit)?
        } else if paths.is_empty() {
            String::new()
        } else {
            repo.diff_range_paths(live_base_sha, tested_commit, &paths)?
        };
        let diff_digest = crate::standards_waiver::sha256_hex(diff.as_bytes());
        Ok(self.attestations.iter().rev().any(|record| {
            record.seq > approval_seq
                && record.rule_id == rule.id
                && record.rule_revision == rule.revision
                && record.manifest_digest == pin.digest
                && record.approval_seq == approval_seq
                && record.paths == paths
                && record.diff_digest == diff_digest
                && crate::standards_waiver::HUMAN_SURFACES.contains(&record.surface.as_str())
                && !record.approver.trim().is_empty()
        }))
    }
}

/// Prefix of the sealed `orchestrator.decision` that records the mission
/// branch commit the final gates and validators accepted. Emitted immediately
/// before `mission.completed`; the hosted merge refuses a mission branch that
/// has moved since (2026-11-10 audit INT-2).
pub const VALIDATED_TIP_DECISION: &str = "validated mission tip: ";

/// The summary of a decision the engine wrote on its own account. A turn
/// that consulted queued user messages records a nonzero count, and its
/// summary is the model's own first line: prose, never an engine marker.
pub fn engine_decision_summary(kind: &crate::events::EventKind) -> Option<&str> {
    match kind {
        crate::events::EventKind::OrchestratorDecision {
            summary,
            consumed_user_messages: None | Some(0),
            ..
        } => Some(summary),
        _ => None,
    }
}

/// The text after [`VALIDATED_TIP_DECISION`] when `kind` is the engine's
/// tip record, which never carries a detail.
pub fn tip_marker(kind: &crate::events::EventKind) -> Option<&str> {
    match kind {
        crate::events::EventKind::OrchestratorDecision { detail: None, .. } => {
            engine_decision_summary(kind)?.strip_prefix(VALIDATED_TIP_DECISION)
        }
        _ => None,
    }
}

/// The commit recorded by the latest [`VALIDATED_TIP_DECISION`], if any.
/// Missions completed before the record existed have none and merge as
/// before. The latest record decides: a malformed one is an error, never a
/// reason to fall back to an earlier pin.
pub fn validated_tip_checked(events: &[crate::events::Event]) -> Result<Option<String>> {
    let Some(sha) = events
        .iter()
        .rev()
        .find_map(|event| tip_marker(&event.kind))
    else {
        return Ok(None);
    };
    let sha = sha.trim();
    if matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(Some(sha.to_string()))
    } else {
        Err(crate::error::EngineError::InvalidState(
            "the latest validated mission tip record does not name a commit".into(),
        ))
    }
}

/// [`validated_tip_checked`] for callers that treat an unusable record the
/// same as none and then refuse for want of a pin.
pub fn validated_tip(events: &[crate::events::Event]) -> Option<String> {
    validated_tip_checked(events).ok().flatten()
}

/// Runs the gated merge: refuse-if-dirty, then gates, then `--no-ff` merge.
///
/// `executor` is forwarded to the [`crate::merge_gate::MergeSuiteGate`]
/// adapter as-is (production callers wrap the orchestrator's shell runner,
/// tests inject a scripted fake). This function never calls
/// [`GitRepo::push_mission_branch`] or any push — the base branch is only
/// ever advanced locally.
///
/// `standards_pin` is the mission's approved Flight Rules manifest pin
/// (KRZ-342, design D-E), folded from its event log: `None` keeps the merge
/// byte-identical. With a repo-tracked pin, the LIVE base policy is
/// re-resolved against the exact scratch integration diff once the
/// integration commit exists and BEFORE the gate suite runs — an applicable
/// enforced-set difference refuses with [`MergeReport::StandardsDrifted`].
pub fn merge_mission<F>(
    repo: &GitRepo,
    base_branch: &str,
    base_sha: &str,
    mission_branch: &str,
    metadata: Option<KranzCommitMetadata>,
    standards_pin: Option<&crate::types::StandardsPin>,
    executor: F,
) -> Result<MergeReport>
where
    F: Fn(&str, &Path) -> (bool, String),
{
    merge_mission_with_standards_evidence(
        repo,
        base_branch,
        base_sha,
        mission_branch,
        metadata,
        standards_pin,
        &StandardsMergeEvidence::default(),
        executor,
        None,
    )
}

/// The production merge path, including the completed mission's replayed
/// standards evidence. Kept separate from [`merge_mission`] so existing
/// embedders with no Flight Rules pin retain their source-compatible call.
#[allow(clippy::too_many_arguments)]
pub fn merge_mission_with_standards_evidence<F>(
    repo: &GitRepo,
    base_branch: &str,
    base_sha: &str,
    mission_branch: &str,
    metadata: Option<KranzCommitMetadata>,
    standards_pin: Option<&crate::types::StandardsPin>,
    standards_evidence: &StandardsMergeEvidence,
    executor: F,
    accepted_base_policy: Option<&str>,
) -> Result<MergeReport>
where
    F: Fn(&str, &Path) -> (bool, String),
{
    merge_with_external_stage(
        repo,
        base_branch,
        base_sha,
        mission_branch,
        metadata,
        standards_pin,
        standards_evidence,
        executor,
        None,
        None,
        accepted_base_policy,
    )
}

/// Production merge with approval-pinned external gates and a single-writer
/// audit session. The invoking capability supplies consent, never a checker.
#[allow(clippy::too_many_arguments)]
pub fn merge_mission_with_external_evidence<F>(
    repo: &GitRepo,
    base_branch: &str,
    base_sha: &str,
    mission_branch: &str,
    metadata: Option<KranzCommitMetadata>,
    standards_pin: Option<&crate::types::StandardsPin>,
    standards_evidence: &StandardsMergeEvidence,
    executor: F,
    paths: &crate::paths::MissionPaths,
    actor: crate::live_permission::Actor,
    accepted_base_policy: Option<&str>,
) -> Result<MergeReport>
where
    F: Fn(&str, &Path) -> (bool, String),
{
    let mut audit = external::Audit::open(repo, paths, actor)?;
    let events_file = paths.events_file();
    let validated = if events_file.exists() {
        validated_tip_checked(&crate::event_log::read_events_checked(paths)?)?
    } else {
        None
    };
    if let Some(audit) = &audit {
        audit.verify_target(base_branch, base_sha, mission_branch)?;
    }
    let report = merge_with_external_stage(
        repo,
        base_branch,
        base_sha,
        mission_branch,
        metadata,
        standards_pin,
        standards_evidence,
        executor,
        audit.as_mut(),
        validated.as_deref(),
        accepted_base_policy,
    );
    if let Some(audit) = &mut audit {
        // A failed audit write cannot undo an already-landed local merge.
        if let Err(error) = audit.record_outcome(&report) {
            tracing::error!(%error, "could not record merge outcome");
        }
    }
    report
}

#[allow(clippy::too_many_arguments)]
fn merge_with_external_stage<F>(
    repo: &GitRepo,
    base_branch: &str,
    base_sha: &str,
    mission_branch: &str,
    metadata: Option<KranzCommitMetadata>,
    standards_pin: Option<&crate::types::StandardsPin>,
    standards_evidence: &StandardsMergeEvidence,
    executor: F,
    mut external: Option<&mut external::Audit>,
    validated_tip: Option<&str>,
    accepted_base_policy: Option<&str>,
) -> Result<MergeReport>
where
    F: Fn(&str, &Path) -> (bool, String),
{
    // Every git command this merge issues — primary tree and scratch worktree
    // alike — runs with hooks disabled: the scratch worktree shares the
    // primary `.git`, so mission-authored gate code could plant
    // `.git/hooks/*` and have the merge's own checkout/merge/worktree
    // commands execute it with the server's full environment (exactly what
    // the sanitized gate executor withholds). Worker-side git is untouched.
    let repo = &repo.with_hooks_disabled()?;

    if !repo.is_clean_tracked_strict()? {
        return Ok(MergeReport::RefusedDirtyTree);
    }
    let primary_head_before_gates = repo.head_sha()?;
    let primary_branch_before_gates = repo.current_branch()?;

    // Resolve moving refs once. Every read, merge, and final advance below
    // uses these SHAs so a late branch update cannot bypass validation.
    let live_base_sha = repo.branch_tip(base_branch)?;
    let mission_tip_sha = repo.branch_tip(mission_branch)?;
    if let Some(validated) = validated_tip.filter(|sha| *sha != mission_tip_sha) {
        return Ok(MergeReport::RefusedPreMerge {
            detail: format!(
                "mission branch {mission_branch:?} is at {mission_tip_sha}, not the commit \
                 its validators and final gates accepted ({validated}); refusing to merge \
                 content that was never validated. Review the extra commits and merge \
                 manually, or re-run the mission."
            ),
        });
    }

    // The gate suite and the secret allowlist below are read from the live
    // base. If either differs from the approval-time base, somebody changed
    // the policy this mission is judged by since a human last looked. That is
    // legitimate when the operator did it (adding a reviewed fingerprint and
    // retrying is the documented way out of a scan refusal) and an attack
    // when a worker moved the base ref, and the commit graph cannot tell the
    // two apart. So the change is refused until the caller accepts the exact
    // policy now in force, by digest.
    if live_base_sha != base_sha {
        let files = base_policy_changes(repo, base_sha, &live_base_sha)?;
        if !files.is_empty() {
            let policy_digest = base_policy_digest(repo, &live_base_sha)?;
            if accepted_base_policy != Some(policy_digest.as_str()) {
                return Ok(MergeReport::BasePolicyChanged {
                    files,
                    policy_digest,
                    base_sha: base_sha.to_string(),
                    live_base: live_base_sha,
                });
            }
        }
    }

    let findings = repo.secret_scan_range(Some(&live_base_sha), base_sha, &mission_tip_sha)?;
    if !findings.is_empty() {
        return Ok(MergeReport::SecretScanFailed { findings });
    }

    let changed_paths = repo.changed_paths(base_sha, &mission_tip_sha)?;
    let gate_bytes = match repo.show_file(&live_base_sha, MERGE_GATES_PATH)? {
        Some(bytes) => bytes,
        None => {
            return Ok(MergeReport::GateConfigInvalid {
                detail: format!(
                    "live base branch {base_branch:?} has no tracked {MERGE_GATES_PATH}; add an explicit repo gate suite before merging"
                ),
            })
        }
    };
    let gate_suite = match parse_gate_suite(&gate_bytes) {
        Ok(suite) => suite,
        Err(detail) => return Ok(MergeReport::GateConfigInvalid { detail }),
    };

    let stale_base = stale_base_warning(repo, base_branch, &live_base_sha, base_sha)?;
    let merge_message = metadata
        .as_ref()
        .map(|metadata| with_kranz_trailers(&format!("Merge {mission_branch}"), metadata));

    // Only the owner of a freshly created worktree can remove it.
    // A prefix cannot distinguish a crash remnant from operator work.
    let scratch_path =
        std::env::temp_dir().join(format!("kranz-merge-{}", uuid::Uuid::new_v4().simple()));
    repo.add_detached_worktree(&scratch_path, &live_base_sha)?;
    // RAII cleanup, created immediately after the worktree so a panic or an
    // overlooked error path cannot leak it. Drop is best-effort (warn, never
    // propagate): a merge that already landed must be reported as Merged,
    // not turned into an error by a failed cleanup.
    let _scratch_cleanup = ScratchWorktree {
        repo,
        path: scratch_path.clone(),
    };

    let scratch = GitRepo::open(&scratch_path)?.with_hooks_disabled()?;
    match scratch.merge_no_ff_with_message(&mission_tip_sha, merge_message.as_deref())? {
        MergeOutcome::Conflict { files } => return Ok(MergeReport::Conflict { files }),
        MergeOutcome::RefusedPreMerge { detail } => {
            return Ok(MergeReport::RefusedPreMerge { detail })
        }
        MergeOutcome::Clean => {}
    }
    let tested_commit = scratch.head_sha()?;
    if let Some(audit) = &mut external {
        audit.prepare(repo, &scratch, &live_base_sha)?;
    }

    // Flight Rules policy-drift check (KRZ-342, design D-E): re-resolve the
    // LIVE base standards policy against the exact scratch integration diff
    // (live_base..tested_commit — what this merge would add to the base) and
    // compare the applicable ENFORCED set against the approved pin's. A
    // difference refuses BEFORE the gate suite: the mission needs explicit
    // revalidation/reapproval, not a green gate run under policy the
    // operator never consented to. `None` pin ⇒ skip, byte-identical.
    if let Some(pin) = standards_pin {
        let integration_paths = repo.changed_paths(&live_base_sha, &tested_commit)?;
        if let Some(drift) =
            crate::pack::resolution::merge_drift(repo, &live_base_sha, pin, &integration_paths)
                .map_err(crate::error::EngineError::Git)?
        {
            return Ok(MergeReport::StandardsDrifted {
                approved_digest: drift.approved_digest,
                current_digest: drift.current_digest,
                changed_rules: drift.changed_rules,
            });
        }

        // KRZ-346 (D-F): checker bindings and commands come only from the
        // approval pin. Deterministic merge rules execute once per stable
        // gate id against the exact scratch integration tree. Approved rules
        // and enforced SHOULDs still execute but remain advisory; only an
        // enforced MUST can refuse the merge.
        let rules = crate::standards_enforcement::applicable_rules(
            pin,
            &[crate::pack::standards::RuleStage::Merge],
            &integration_paths,
        );
        let mut gate_rules: std::collections::BTreeMap<
            String,
            (&crate::types::PinnedGate, Vec<&crate::types::PinnedRule>),
        > = std::collections::BTreeMap::new();
        for rule in &rules {
            match crate::standards_enforcement::checker_binding(pin, rule, &integration_paths) {
                crate::standards_enforcement::CheckerBinding::Gate(gate) => {
                    gate_rules
                        .entry(gate.id.clone())
                        .or_insert_with(|| (gate, Vec::new()))
                        .1
                        .push(rule);
                }
                crate::standards_enforcement::CheckerBinding::AgentJudgement => {
                    if crate::standards_enforcement::rule_mode(rule)
                        == crate::standards_enforcement::RuleMode::Authoritative
                        && !standards_evidence.passed.contains(&rule.id)
                        && !standards_evidence.current_waiver(
                            repo,
                            &live_base_sha,
                            &tested_commit,
                            &integration_paths,
                            pin,
                            rule,
                            None,
                        )?
                    {
                        return Ok(MergeReport::StandardsFailed {
                            rule_id: rule.id.clone(),
                            checker: rule.checker.clone().unwrap_or_default(),
                            output: "no positive or exact-waived final checker evidence is present for this completed mission".to_string(),
                        });
                    }
                }
                crate::standards_enforcement::CheckerBinding::ManualAttestation => {
                    if crate::standards_enforcement::rule_mode(rule)
                        == crate::standards_enforcement::RuleMode::Authoritative
                        && !standards_evidence.current_attestation(
                            repo,
                            &live_base_sha,
                            &tested_commit,
                            &integration_paths,
                            pin,
                            rule,
                        )?
                        && !standards_evidence.current_waiver(
                            repo,
                            &live_base_sha,
                            &tested_commit,
                            &integration_paths,
                            pin,
                            rule,
                            None,
                        )?
                    {
                        return Ok(MergeReport::StandardsFailed {
                            rule_id: rule.id.clone(),
                            checker: "manual-attestation".to_string(),
                            output: "no authorized attestation or exact waiver matches the scratch integration diff".to_string(),
                        });
                    }
                }
                crate::standards_enforcement::CheckerBinding::Unavailable(detail) => {
                    if crate::standards_enforcement::rule_mode(rule)
                        == crate::standards_enforcement::RuleMode::Authoritative
                    {
                        return Ok(MergeReport::StandardsFailed {
                            rule_id: rule.id.clone(),
                            checker: rule
                                .checker
                                .clone()
                                .unwrap_or_else(|| "<missing>".to_string()),
                            output: detail,
                        });
                    }
                }
            }
        }
        for (_gate_id, (gate, bound_rules)) in gate_rules {
            let (passed, output) = executor(&gate.command, scratch.root());
            if passed {
                continue;
            }
            for rule in bound_rules.into_iter().filter(|rule| {
                crate::standards_enforcement::rule_mode(rule)
                    == crate::standards_enforcement::RuleMode::Authoritative
            }) {
                let finding = crate::standards_enforcement::failure_finding(
                    pin,
                    rule,
                    &scrub::scrub(&format!(
                        "checker `{}` failed for {} r{}: {}",
                        gate.id, rule.id, rule.revision, output
                    )),
                );
                if !standards_evidence.current_waiver(
                    repo,
                    &live_base_sha,
                    &tested_commit,
                    &integration_paths,
                    pin,
                    rule,
                    Some(&finding),
                )? {
                    return Ok(MergeReport::StandardsFailed {
                        rule_id: rule.id.clone(),
                        checker: format!("gate:{}", gate.id),
                        output,
                    });
                }
            }
        }
    }

    // The suite runs through the first-class gate interface (gate.rs) —
    // behavior is unchanged: same commands, same declared order, stop at
    // first failure, suite bytes read from the live base branch above.
    let outcome = MergeSuiteGate::new(scratch.root(), &changed_paths, gate_suite.clone(), executor)
        .evaluate();
    if outcome.verdict == GateVerdict::Fail {
        return Ok(MergeReport::GateFailed {
            gate: outcome.artefact.reference,
            output: outcome.artefact.detail.unwrap_or_default(),
        });
    }

    if let Some(audit) = &mut external {
        if let Err(error) = audit.evaluate(
            repo,
            &scratch,
            &live_base_sha,
            &mission_tip_sha,
            &gate_suite,
            &changed_paths,
        ) {
            return Ok(MergeReport::RefusedPreMerge {
                detail: error.to_string(),
            });
        }
    }
    let post_gate_head = scratch.head_sha()?;
    let tracked_tree_clean = scratch.is_clean_tracked_strict()?;
    if post_gate_head != tested_commit || !tracked_tree_clean {
        return Ok(MergeReport::RefusedPreMerge {
            detail: format!(
                "merge gates mutated the integrated tree: expected HEAD {tested_commit}, \
                 found {post_gate_head}, tracked files clean={tracked_tree_clean}; \
                 refusing to land bytes other than the tested commit"
            ),
        });
    }

    // Production holds the repo-wide busy guard throughout this call.
    // Re-check anyway so external/manual movement fails closed.
    let current_base = repo.branch_tip(base_branch)?;
    if current_base != live_base_sha {
        return Ok(MergeReport::RefusedPreMerge {
            detail: format!(
                "base branch {base_branch:?} moved from {live_base_sha} to {current_base} while gates ran; retry the merge"
            ),
        });
    }

    let primary_head_after_gates = repo.head_sha()?;
    let primary_branch_after_gates = repo.current_branch()?;
    let primary_tree_clean = repo.is_clean_tracked_strict()?;
    if primary_head_after_gates != primary_head_before_gates
        || primary_branch_after_gates != primary_branch_before_gates
        || !primary_tree_clean
    {
        return Ok(MergeReport::RefusedPreMerge {
            detail: format!(
                "merge gates mutated the primary checkout: expected \
                 {primary_branch_before_gates}@{primary_head_before_gates}, found \
                 {primary_branch_after_gates}@{primary_head_after_gates}, tracked files \
                 clean={primary_tree_clean}; refusing to overwrite operator work"
            ),
        });
    }

    repo.checkout(base_branch)?;
    if let Err(err) = strip_identical_untracked_twins(repo, base_sha, &mission_tip_sha) {
        if primary_branch_before_gates != base_branch {
            let _ = repo.checkout(&primary_branch_before_gates);
        }
        return Err(err);
    }
    match repo.fast_forward_to(&tested_commit) {
        Ok(MergeOutcome::Clean) => Ok(MergeReport::Merged {
            commit: tested_commit,
            stale_base,
        }),
        Ok(MergeOutcome::RefusedPreMerge { detail }) => {
            if primary_branch_before_gates != base_branch {
                let _ = repo.checkout(&primary_branch_before_gates);
            }
            Ok(MergeReport::RefusedPreMerge { detail })
        }
        Ok(MergeOutcome::Conflict { .. }) => unreachable!("--ff-only cannot create conflicts"),
        Err(err) => {
            if primary_branch_before_gates != base_branch {
                let _ = repo.checkout(&primary_branch_before_gates);
            }
            Err(err)
        }
    }
}

/// RAII cleanup for the merge's detached scratch worktree.
///
/// Removal lives in `Drop` so a panic mid-merge (or an error path this module
/// missed) cannot leak the temp directory and its
/// `.git/worktrees/kranz-merge-*` registration. Cleanup is best-effort: a
/// failure is logged at warn and never propagated, so a merge whose report is
/// already decided keeps that report.
struct ScratchWorktree<'a> {
    repo: &'a GitRepo,
    path: std::path::PathBuf,
}

impl Drop for ScratchWorktree<'_> {
    fn drop(&mut self) {
        if let Err(error) = self.repo.remove_worktree(&self.path) {
            tracing::warn!(
                path = %self.path.display(),
                %error,
                "failed to remove merge scratch worktree; inspect before manual cleanup"
            );
        }
    }
}

fn stale_base_warning(
    repo: &GitRepo,
    base_branch: &str,
    live_base_sha: &str,
    base_sha: &str,
) -> Result<Option<StaleBaseWarning>> {
    let merge_commits_since_base = repo.merge_commit_count(base_sha, live_base_sha)?;
    if merge_commits_since_base < STALE_BASE_MERGE_THRESHOLD {
        return Ok(None);
    }
    Ok(Some(StaleBaseWarning {
        base_sha: base_sha.to_string(),
        live_base: base_branch.to_string(),
        merge_commits_since_base,
    }))
}

/// Removes untracked working-tree files the incoming merge would touch, but
/// ONLY when their bytes are byte-identical to the version already committed
/// on `mission_branch` — the operator-visibility "preview twins" written
/// straight into the primary tree at canonical mission paths (plan.md,
/// report.md, revised-plan.md) alongside the same paths tracked on the
/// mission branch. Removing an identical file is lossless (the merge would
/// write back the exact same bytes); a divergent or tracked file is left
/// alone so git's own conflict/refusal machinery handles it.
fn strip_identical_untracked_twins(
    repo: &GitRepo,
    base_sha: &str,
    mission_branch: &str,
) -> Result<()> {
    for path in repo.changed_paths(base_sha, mission_branch)? {
        if !repo.is_untracked(&path)? {
            continue;
        }
        let incoming = match repo.show_file(mission_branch, &path)? {
            Some(bytes) => bytes,
            None => continue,
        };
        let full_path = repo.root().join(&path);
        let Ok(meta) = std::fs::symlink_metadata(&full_path) else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }
        let current = match std::fs::read(&full_path) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        if current == incoming {
            std::fs::remove_file(&full_path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tip_marker_tests {
    use super::*;
    use crate::events::{Event, EventKind};

    fn decision(seq: u64, summary: String, detail: Option<&str>, consumed: Option<u32>) -> Event {
        Event {
            seq,
            ts: "2026-12-31T00:00:00Z".parse().unwrap(),
            mission_id: "m-tip".into(),
            kind: EventKind::OrchestratorDecision {
                summary,
                detail: detail.map(str::to_string),
                consumed_user_messages: consumed,
            },
        }
    }

    /// 2026-12-31 audit H2: only the engine's own record pins the tip.
    #[test]
    fn validated_tip_ignores_prose_and_fails_closed_on_a_malformed_record() {
        let pin = |sha: &str| format!("{VALIDATED_TIP_DECISION}{sha}");
        let (a, b) = ("a".repeat(40), "b".repeat(40));
        let engine = decision(1, pin(&a), None, Some(0));
        let legacy = decision(1, pin(&a), None, None);
        let consulted = decision(2, pin(&b), Some("model reply"), Some(1));
        let detailed = decision(2, pin(&b), Some("model reply"), Some(0));
        assert_eq!(
            validated_tip(std::slice::from_ref(&legacy)),
            Some(a.clone())
        );
        for prose in [consulted, detailed] {
            assert_eq!(validated_tip(std::slice::from_ref(&prose)), None);
            assert_eq!(validated_tip(&[engine.clone(), prose]), Some(a.clone()));
        }
        let malformed = decision(2, pin("HEAD~1"), None, Some(0));
        let events = [engine, malformed];
        assert!(validated_tip_checked(&events).is_err());
        assert_eq!(validated_tip(&events), None);
    }
}
