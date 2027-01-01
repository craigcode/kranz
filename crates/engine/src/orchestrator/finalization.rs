//! Final mission gates and approval-pinned completion eligibility.
//! Execution dispatch remains in the parent; persisted contracts are unchanged.

use super::*;

/// Evidence text for a final-gate command assertion that failed, naming the
/// shell it ran under so the operator can tell a Windows `cmd` failure from
/// a POSIX `sh` one.
fn command_failed_evidence(shell_label: &str, command: &str, output: &str) -> String {
    format!("command failed (shell: {shell_label}): {command}\n{output}")
}

/// The note appended to a finding's evidence when the command's own stdout
/// and stderr were empty — most often because the command captured its own
/// output (`out=$(...)`) or ran a silent check (`grep -q`).
const PRINTED_NOTHING_NOTE: &str = "the command printed nothing on stdout or stderr; its \
     output may have been captured by the command itself (for example out=$(...) or \
     grep -q); see gates.md for a visible form.";

const PLAN_RECORD_PIN: &str = "approved plan.json and plan.md digests (SHA-256)";

fn plan_record_digests(json: &[u8], markdown: &[u8]) -> String {
    use crate::standards_waiver::sha256_hex;
    format!("{} {}", sha256_hex(json), sha256_hex(markdown))
}

impl MissionEngine {
    /// Seal the exact engine-rendered bytes, including approval-time estimates
    /// and lint evidence that cannot be reconstructed from today's settings.
    pub(super) fn pin_plan_records(&mut self, json: &str, markdown: &str) -> Result<()> {
        self.emit_decision(
            PLAN_RECORD_PIN,
            Some(plan_record_digests(json.as_bytes(), markdown.as_bytes())),
        )
    }

    /// Read the committed records, never the primary checkout's convenience
    /// copies. Only pins preceding an actual approval can authorize a change.
    fn verify_plan_records(&mut self, tip: &str) -> Result<()> {
        self.log.flush()?;
        let events = crate::event_log::read_events_checked(&self.paths)?;
        let mut pending = None;
        let mut approved = None;
        for event in &events {
            match &event.kind {
                EventKind::OrchestratorDecision {
                    summary, detail, ..
                } if summary == PLAN_RECORD_PIN => {
                    pending = detail.as_deref();
                }
                EventKind::PlanApproved { plan, .. } | EventKind::PlanRevised { plan, .. } => {
                    approved = Some((plan, pending.take()));
                }
                _ => {}
            }
        }
        let Some((plan, pin)) = approved else {
            return Err(EngineError::InvalidState(
                "missing approved plan in event log".into(),
            ));
        };
        let repo = self.active_repo();
        let record = |name: &str| -> Result<Vec<u8>> {
            let path = format!(".kranz/missions/{}/{name}", self.state.mission.id);
            let entries = repo.ls_tree_recursive(tip, &path)?;
            if !matches!(entries.as_slice(), [entry] if entry.path == path && entry.mode == "100644" && entry.kind == "blob")
            {
                return Err(EngineError::InvalidState(format!(
                    "expected regular approved {name}"
                )));
            }
            repo.show_file(tip, &path)?
                .ok_or_else(|| EngineError::InvalidState(format!("missing approved {name}")))
        };
        let json = record("plan.json")?;
        let matches = if let Some(pin) = pin {
            plan_record_digests(&json, &record("plan.md")?) == pin
        } else {
            // Legacy approvals have a structured plan but no digest for the
            // Markdown rendering. Do not invent authority from a Git subject.
            serde_json::to_value(serde_json::from_slice::<Plan>(&json)?)?
                == serde_json::to_value(plan)?
        };
        if !matches {
            return Err(EngineError::InvalidState(
                "committed plan records differ from the sealed approval".into(),
            ));
        }
        Ok(())
    }

    pub(super) fn block_reviewer_independence(
        &mut self,
        milestone_id: &str,
        detail: String,
    ) -> Result<()> {
        let reason = format!(
            "reviewer independence blocked: {detail}; restore a compatible reviewer/worker \
             pairing or start a newly approved mission; the approved requirement cannot be waived"
        );
        self.emit_decision(&reason, None)?;
        self.emit(EventKind::MilestoneBlocked {
            block_context: Some(BlockContext::engine(BlockCause::ReviewerIndependence)),
            milestone_id: milestone_id.to_string(),
            reason,
        })?;
        Ok(())
    }

    pub(super) fn check_completion_review(&mut self, milestone_id: Option<&str>) -> Result<bool> {
        if !self
            .state
            .mission
            .reviewer_independence
            .is_some_and(|policy| !policy.is_empty())
        {
            return Ok(true);
        }
        self.log.flush()?;
        let events = crate::event_log::read_events_checked(&self.paths)?;
        match crate::reviewer_independence::check_completion(&self.state, &events, milestone_id) {
            Ok(()) => Ok(true),
            Err(blocked) => {
                self.block_reviewer_independence(&blocked.milestone_id, blocked.detail)?;
                Ok(false)
            }
        }
    }

    // -----------------------------------------------------------------------
    // Final contract gate (h)
    // -----------------------------------------------------------------------

    /// All milestones complete: run every `command` assertion ourselves and
    /// put `agent-judgement` assertions to the orchestrator. Failures become
    /// findings on the last milestone. Command-assertion findings are
    /// **non-waivable** (a RED cargo test must not become COMPLETE by model
    /// discretion) but remain **fixable** through [`Self::convert_findings`] —
    /// the orchestrator may emit fix features or, if the fix-cycle cap is
    /// spent, the mission blocks. Agent-judgement / synthesized findings may
    /// still be waived.
    /// Returns `Some(status)` to end `run()`, `None` to continue the loop.
    pub(super) async fn final_gate(&mut self) -> Result<Option<MissionStatus>> {
        if self.state.mission.status != MissionStatus::Validating {
            self.emit(EventKind::MissionValidating {})?;
        }

        // Deterministic non-emptiness safety net (feature f-2-2, tightened by
        // f-1-1): a mission whose deliverable diff against the pinned base
        // is empty must terminate Failed, independent of and BEFORE any
        // contract assertion — a green contract can never override an empty
        // deliverable. Two checks run here, in order, both ahead of the
        // command/agent-judgement assertions below:
        //   1. commit-count: no non-meta feature commits landed at all.
        //   2. net-diff (f-1-1): non-meta commits landed, but their combined
        //      effect on the tree is empty once mission-record paths are
        //      excluded — e.g. a commit immediately reverted, or an
        //      `--allow-empty` commit with an ordinary subject. Both pass
        //      check 1 (commit count > 0) yet deliver nothing.
        let base = match self.state.mission.base_sha.as_deref() {
            Some(sha) if !sha.is_empty() => sha.to_string(),
            _ => self.state.mission.base_branch.clone(),
        };
        // The meta exemption is path-verified, not subject-only: a worker
        // titling its commit "[kranz] mission report cleanup" while touching
        // real files must still count as a deliverable, or a forged subject
        // could hide worker writes from this gate (and desync it from the
        // path sweep, which applies the same check — see
        // contract_sweep::is_meta_commit_with_paths). Each commit is diffed
        // against its own FIRST parent (`commit_changed_paths`), never the
        // previous range entry — chaining interleaves merge parents and can
        // fail a genuine meta commit's path check, inflating the count.
        let reviewed_checkout = validator_integrity::CheckoutFingerprint::capture_final(
            self.active_repo(),
            &self.state.mission,
        )?;
        let commits = self
            .active_repo()
            .commits_between(&base, &reviewed_checkout.head)?;
        let gate_mission_id = self.state.mission.id.clone();
        let mut non_meta_commit_count = 0usize;
        // The union of paths the mission diff touches — the `whenPaths`
        // scoping input for pack gates below (merge-gate idiom: a scoped
        // gate runs when at least one changed path sits under a prefix).
        let mut changed_paths: std::collections::HashSet<String> = std::collections::HashSet::new();
        // The DELIVERABLE subset (worker-authored commits only — engine meta
        // commits like plan.json/report.md are excluded): the Flight Rules
        // envelope check's "actual changed paths" (D-E). Approval resolved
        // against the deliverable-describing touch set, so the comparison
        // basis must match — an enforced rule scoped at `.kranz/` must not
        // newly "apply" merely because the engine committed mission records.
        let mut deliverable_paths: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        for commit in &commits {
            let paths = commit_changed_paths(self.active_repo(), &commit.sha)?;
            if !contract_sweep::is_meta_commit_with_paths(&commit.subject, &gate_mission_id, &paths)
            {
                non_meta_commit_count += 1;
                deliverable_paths.extend(paths.iter().cloned());
            }
            changed_paths.extend(paths);
        }
        let mut all_changed_paths: Vec<String> = changed_paths.iter().cloned().collect();
        all_changed_paths.sort();
        let mut actual_paths: Vec<String> = deliverable_paths.iter().cloned().collect();
        actual_paths.sort();
        if non_meta_commit_count == 0 {
            // Same mission-end clear as complete_mission: no open question
            // may outlive the mission in the pending-decision projection.
            self.clear_open_questions("mission failed", |_| true)?;
            self.emit(EventKind::MissionFailed {
                reason: format!(
                    "no deliverable commits landed on the mission branch: \
                     {base}..HEAD contains 0 feature commits (only engine/meta \
                     commits). Refusing to COMPLETE on an empty deliverable diff."
                ),
            })?;
            return Ok(Some(MissionStatus::Failed));
        }

        // Net-diff check (feature f-1-1): non-meta commits exist, but a
        // commit followed by its revert, or an `--allow-empty` commit with
        // an ordinary subject, both land a non-meta commit while changing
        // nothing. Diff the two trees directly (not per-commit) so an
        // add-then-revert pair cancels out, and drop mission-record paths
        // (plan.json, plan.md, revised-plan.md, research.md, report.md,
        // .kranz/missions/index.md) before judging emptiness.
        let net_changed_paths = self
            .active_repo()
            .changed_paths(&base, &reviewed_checkout.head)?;
        let net_non_record_paths = net_changed_paths
            .iter()
            .filter(|path| !contract_sweep::is_mission_record_path(&gate_mission_id, path))
            .count();
        if net_non_record_paths == 0 {
            self.clear_open_questions("mission failed", |_| true)?;
            self.emit(EventKind::MissionFailed {
                reason: format!(
                    "net deliverable diff {base}..HEAD is empty once mission records are \
                     excluded: {non_meta_commit_count} non-meta commit(s) cancel out. \
                     Refusing to COMPLETE on an empty deliverable diff."
                ),
            })?;
            return Ok(Some(MissionStatus::Failed));
        }

        // Also protect replay of a milestone completed by an older engine:
        // the status alone never proves the required reviewer actually ran.
        if !self.check_completion_review(None)? {
            return Ok(Some(MissionStatus::Blocked));
        }
        if !self.check_final_review_checkout(&reviewed_checkout)? {
            return Ok(Some(MissionStatus::Blocked));
        }

        // Flight Rules envelope check (KRZ-342, design D-E): re-resolve the
        // approval-pinned source snapshot (the mission's pinned base sha —
        // immutable, so exactly the bytes approval read) against the ACTUAL
        // changed paths. A newly applicable ENFORCED rule means the mission
        // escaped its approved policy envelope (a touch-set grant widened
        // scope, or an out-of-contract write slipped the sweep): park for
        // revision/reapproval rather than judge against a moving set. The
        // declared-touch-set overlap makes approval's selection a superset of
        // anything an in-envelope diff can activate, so an in-envelope
        // mission can never false-positive here. Deterministic and cheap —
        // runs before any command/assertion spend below.
        if let Some(pin) = self.state.mission.standards_manifest.clone() {
            let pin_base = self
                .state
                .mission
                .base_sha
                .clone()
                .unwrap_or_else(|| self.state.mission.base_branch.clone());
            let envelope = crate::pack::resolution::newly_applicable_enforced(
                &self.repo,
                &pin_base,
                &pin,
                &actual_paths,
            );
            let park_reason = match envelope {
                Ok(newly) if newly.is_empty() => None,
                Ok(newly) => Some(format!(
                    "newly applicable enforced Flight Rules rule(s) outside the approved \
                     manifest pin: {} — the mission escaped its approved policy envelope; \
                     revise the plan and re-approve (D-E)",
                    newly
                        .iter()
                        .map(|rule| format!("{} r{}", rule.id, rule.revision))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
                // The approval snapshot itself is unreadable — fail closed:
                // never judge against a policy that cannot be read.
                Err(error) => Some(error),
            };
            if let Some(reason) = park_reason {
                let li = self.state.mission.milestones.len() - 1;
                let last_milestone_id = self.state.mission.milestones[li].id.clone();
                self.emit_decision(
                    "standards envelope escaped — parked for revision/reapproval",
                    Some(reason.clone()),
                )?;
                self.emit(EventKind::MilestoneBlocked {
                    block_context: Some(BlockContext::engine(BlockCause::Validation)),
                    milestone_id: last_milestone_id,
                    reason,
                })?;
                return Ok(None);
            }
        }

        // A pack read from the working tree must still be the pack run start
        // recorded. Checked before any gate or assertion runs, so a pack
        // rewritten during the mission never judges that mission.
        let pack_events = crate::event_log::read_events_checked(&self.paths)?;
        if let Some(recorded) = crate::pack::integrity::recorded_digest(&pack_events) {
            let current = crate::pack::integrity::working_tree_digest(
                &self.state.config,
                &self.repo,
                &self.paths.repo_root,
                self.state.mission.base_sha.as_deref(),
            );
            let park_reason = match current {
                Ok(Some(current)) if current == recorded => None,
                Ok(_) => Some(
                    "the pack this mission reads from the working tree is not the pack \
                     recorded at run start; restore the pack directory to its state at run \
                     start (remove any files generated since, such as caches) and unblock, \
                     or abandon this mission and start a new one against the changed pack"
                        .to_string(),
                ),
                // An unreadable pack cannot be shown to be unchanged.
                Err(error) => Some(format!("cannot verify the working-tree pack: {error}")),
            };
            if let Some(reason) = park_reason {
                let li = self.state.mission.milestones.len() - 1;
                let last_milestone_id = self.state.mission.milestones[li].id.clone();
                self.emit_decision(
                    "working-tree pack changed since run start — parked",
                    Some(reason.clone()),
                )?;
                self.emit(EventKind::MilestoneBlocked {
                    block_context: Some(BlockContext::engine(BlockCause::Validation)),
                    milestone_id: last_milestone_id,
                    reason,
                })?;
                return Ok(None);
            }
        }

        let contract = self.state.mission.validation_contract.clone();
        let mut findings: Vec<Finding> = Vec::new();
        if let Some(review) = crate::review_artifact::parse_from_goal(&self.state.mission.goal)? {
            findings.extend(crate::review_artifact::deliverable_findings(
                self.active_repo(),
                &base,
                "HEAD",
                &actual_paths,
                &review,
            )?);
        }
        // agent-env-clear: command assertions run with a CLEARED environment
        // (minimal allowlist + scratch HOME + toolchain caches + any
        // contractEnvPassthrough names) — ambient secrets never reach them.
        let gate_base_sha = self.state.mission.base_sha.clone();
        let snapshot =
            validator_snapshot::GateSnapshot::create(self.active_repo(), &reviewed_checkout.head)?;
        let env = self.contract_command_env(snapshot.home(), gate_base_sha.as_deref())?;
        // engine-gates-sandbox-wrapped: the same commands then run under the
        // resolved worker sandbox profile (a no-op Disabled wrap when
        // enforce == off). Resolved ONCE for the whole final gate — every
        // assertion below shares the gate tree + contract scratch shape.
        let gate_root = snapshot.path().to_path_buf();
        let mut gate_sandbox = self.gate_sandbox(&snapshot)?;
        let contract_shell = self.contract_shell(&gate_root, &gate_sandbox);
        self.emit_decision(
            "contract commands run under the resolved contract shell",
            Some(format!("shell: {}", contract_shell.label())),
        )?;

        // command assertions — engine-run (design.md: the hard gate).
        let final_gate_milestone_id = self
            .state
            .mission
            .milestones
            .last()
            .expect("mission has at least one milestone")
            .id
            .clone();
        for assertion in contract
            .iter()
            .filter(|a| a.check == AssertionCheck::Command)
        {
            let Some(command) = assertion.command.as_deref() else {
                if let Err(error) = self.emit(EventKind::ContractCommandResult {
                    milestone_id: final_gate_milestone_id.clone(),
                    result: crate::command_result::missing_command(
                        &assertion.id,
                        crate::command_result::CommandStage::FinalGate,
                    ),
                }) {
                    gate_sandbox.cleanup()?;
                    return Err(error);
                }
                findings.push(Finding {
                    command_outcome: Some(CommandOutcome {
                        exit_code: None,
                        signal: None,
                        timed_out: false,
                        could_not_start: true,
                        limit_secs: None,
                        limit_source: None,
                        artefact_ref: None,
                        printed_nothing: false,
                    }),
                    subject: assertion.id.clone(),
                    severity: "critical".to_string(),
                    evidence: "assertion has check=command but no command".to_string(),
                    suggested_fix: String::new(),
                    // Same class as a failing command: not waivable by model
                    // discretion.
                    class: "command-assertion".to_string(),
                    rule: None,
                });
                continue;
            };
            let limit = crate::contract_timeout::resolve(assertion, &self.state.config);
            let run = crate::command_exec::run_contract_command_timed(
                &gate_root,
                command,
                limit.duration(),
                &env,
                &gate_sandbox,
                &contract_shell,
            )
            .await;
            let failed = run.timed_out || run.code != Some(0);
            let artefact_rel = if failed {
                crate::command_output::write_failed_output(
                    &self.paths.runs_dir(),
                    &final_gate_milestone_id,
                    crate::command_result::CommandStage::FinalGate,
                    &assertion.id,
                    &run,
                    limit.secs,
                )
            } else {
                None
            };
            let artefact_ref = artefact_rel.as_deref().map(gate_results::file_artefact_ref);

            let mut result = crate::command_result::from_run(
                &assertion.id,
                crate::command_result::CommandStage::FinalGate,
                &run,
            );
            result.artefact_ref = artefact_ref.clone();
            if let Err(error) = self.emit(EventKind::ContractCommandResult {
                milestone_id: final_gate_milestone_id.clone(),
                result,
            }) {
                gate_sandbox.cleanup()?;
                return Err(error);
            }

            gate_sandbox.check_cleanup()?;
            if !self.verify_after_gate(&reviewed_checkout, &snapshot, &mut gate_sandbox)? {
                return Ok(Some(MissionStatus::Blocked));
            }
            let command_outcome = Some(crate::command_output::command_outcome(
                &run,
                limit.secs,
                limit.source.label(),
                artefact_ref.clone(),
            ));
            let printed_nothing = command_outcome
                .as_ref()
                .expect("just constructed above")
                .printed_nothing;
            let outcome_line =
                crate::command_output::command_outcome_evidence_line(&run, artefact_rel.as_deref());

            if run.timed_out {
                let mut evidence = format!(
                    "command timed out after {secs}s (limit for {id}: {secs}s from {source}; \
                     raise it with the assertion's timeoutSecs or the operator's \
                     contractCommandTimeoutSecs in ~/.kranz/config.json, at most 14400s) — \
                     the command did not finish; no failure was observed (shell: {shell}): \
                     {command}\n{output}",
                    secs = limit.secs,
                    id = assertion.id,
                    source = limit.source.label(),
                    shell = contract_shell.label(),
                    output = run.output,
                );
                evidence.push('\n');
                evidence.push_str(&outcome_line);
                if printed_nothing {
                    evidence.push('\n');
                    evidence.push_str(PRINTED_NOTHING_NOTE);
                }
                findings.push(Finding {
                    command_outcome,
                    subject: assertion.id.clone(),
                    severity: "critical".to_string(),
                    evidence: scrub::scrub(&evidence),
                    suggested_fix: String::new(),
                    class: "command-assertion".to_string(),
                    rule: None,
                });
            } else if run.code != Some(0) {
                let mut evidence =
                    command_failed_evidence(&contract_shell.label(), command, &run.output);
                evidence.push('\n');
                evidence.push_str(&outcome_line);
                if printed_nothing {
                    evidence.push('\n');
                    evidence.push_str(PRINTED_NOTHING_NOTE);
                }
                findings.push(Finding {
                    command_outcome,
                    subject: assertion.id.clone(),
                    severity: "critical".to_string(),
                    evidence: scrub::scrub(&evidence),
                    suggested_fix: String::new(),
                    class: "command-assertion".to_string(),
                    rule: None,
                });
            }
        }

        // Named contract gates at the final-gate surface (ticket
        // contract-validation-gates.md): the static, deterministic classes
        // (vacuous-filter, wrong-polarity, env-sensitive) re-checked against
        // the ACTIVE tree — e.g. a negated grep whose target is still absent
        // here passed vacuously, and its green contributes nothing. The
        // passes-on-base gate is absent: the work has landed, so passing on
        // base is now expected. Advisory only, same posture as at approval:
        // the command outcomes and findings above are unchanged — this
        // records the named verdicts so a vacuously-green contract is
        // visible in the event log instead of silently trusted.
        //
        // ONE shared pipeline (pack gates + KRZ-346 Flight Rules): engine
        // floors register first, then prepared deterministic pack/checker
        // outcomes, then contextual/manual outcomes in the model-judged
        // section. Commands/model turns finish before registration because
        // Gate::evaluate is synchronous and the pipeline is not Send.
        //
        // A standards mission consumes approval-pinned gate declarations —
        // never `load_for_config` from the mission worktree. Schema-2/3 packs
        // (no standards pin) retain their legacy live advisory gate path.
        let standards_pin = self.state.mission.standards_manifest.clone();
        let gate_applicability_paths = standards_pin
            .as_ref()
            .map(|pin| crate::pack::resolution::evaluation_paths(pin, &all_changed_paths))
            .unwrap_or_else(|| all_changed_paths.clone());
        let mut standards_rules = standards_pin
            .as_ref()
            .map(|pin| {
                crate::standards_enforcement::applicable_rules(
                    pin,
                    &[
                        crate::pack::standards::RuleStage::Validation,
                        crate::pack::standards::RuleStage::Merge,
                    ],
                    &actual_paths,
                )
            })
            .unwrap_or_default();
        standards_rules.sort_by(|left, right| left.id.cmp(&right.id));

        let mut gate_rule_ids: std::collections::BTreeMap<String, Vec<String>> =
            std::collections::BTreeMap::new();
        let mut contextual_rules = Vec::new();
        let mut prepared_standard_reports = Vec::new();
        let enforcement_events = if standards_pin.is_some() {
            if let Err(error) = self.log.flush() {
                gate_sandbox.cleanup()?;
                return Err(error);
            }
            match crate::event_log::read_events_checked(&self.paths) {
                Ok(events) => events,
                Err(error) => {
                    gate_sandbox.cleanup()?;
                    return Err(error);
                }
            }
        } else {
            Vec::new()
        };
        if let Some(pin) = standards_pin.as_ref() {
            for rule in &standards_rules {
                match crate::standards_enforcement::checker_binding(pin, rule, &actual_paths) {
                    crate::standards_enforcement::CheckerBinding::Gate(gate) => {
                        gate_rule_ids
                            .entry(gate.id.clone())
                            .or_default()
                            .push(rule.id.clone());
                    }
                    crate::standards_enforcement::CheckerBinding::AgentJudgement => {
                        contextual_rules.push(rule.clone());
                    }
                    crate::standards_enforcement::CheckerBinding::ManualAttestation => {
                        let attestation = match crate::standards_attestation::active_attestation(
                            self.active_repo(),
                            &enforcement_events,
                            &self.state.mission.id,
                            pin,
                            rule,
                            &base,
                            "HEAD",
                        ) {
                            Ok(attestation) => attestation,
                            Err(error) => {
                                gate_sandbox.cleanup()?;
                                return Err(error);
                            }
                        };
                        let artefact = crate::gate::ArtefactRef::new(format!(
                            "manual attestation for {} r{}",
                            rule.id, rule.revision
                        ));
                        let outcome = if let Some(attestation) = attestation {
                            crate::gate::GateOutcome::pass(artefact.with_detail(format!(
                                "standards.attestation.approved seq {} by {} via {}: {}",
                                attestation.seq,
                                attestation.approver,
                                attestation.surface,
                                attestation.reason
                            )))
                        } else {
                            crate::gate::GateOutcome::fail(artefact.with_detail(
                                "no current authorized manual attestation is recorded for \
                                 this exact pinned rule and diff",
                            ))
                        };
                        prepared_standard_reports.push(crate::gate::GateReport {
                            name: format!("standards-manual:{}", rule.id),
                            kind: crate::gate::GateKind::ModelJudged,
                            outcome: outcome.with_rule_ids(vec![rule.id.clone()]),
                        });
                    }
                    crate::standards_enforcement::CheckerBinding::Unavailable(reason) => {
                        prepared_standard_reports.push(crate::gate::GateReport {
                            name: format!("standards-binding:{}", rule.id),
                            kind: crate::gate::GateKind::Deterministic,
                            outcome: crate::gate::GateOutcome::fail(
                                crate::gate::ArtefactRef::new(format!(
                                    "checker binding for {} r{}",
                                    rule.id, rule.revision
                                ))
                                .with_detail(reason),
                            )
                            .with_rule_ids(vec![rule.id.clone()]),
                        });
                    }
                }
            }
        }

        let (pack_name, pinned_gate_decls) = if let Some(pin) = standards_pin.as_ref() {
            (Some(pin.pack_name.clone()), pin.gates.clone())
        } else {
            // No standards pin: fall back to the pack's own gate decls, read
            // at the mission's pinned base so a mission-branch edit to a
            // tracked pack cannot reshape what the final gate judges.
            let pack = match crate::pack::load_for_config_at_ref(
                &self.state.config,
                &self.repo,
                &self.paths.repo_root,
                self.state.mission.base_sha.as_deref(),
            )
            .map_err(EngineError::Config)
            {
                Ok(pack) => pack,
                Err(error) => {
                    gate_sandbox.cleanup()?;
                    return Err(error);
                }
            };
            let name = pack.as_ref().map(|pack| pack.name.clone());
            let gates = pack
                .as_ref()
                .map(|pack| {
                    pack.gates
                        .iter()
                        .map(|gate| crate::types::PinnedGate {
                            id: gate.name.clone(),
                            command: gate.command.clone(),
                            when_paths: gate.when_paths.clone(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            (name, gates)
        };
        let mut pack_gates: Vec<crate::pack::PackGate> = Vec::new();
        for decl in &pinned_gate_decls {
            let linked = gate_rule_ids.contains_key(&decl.id);
            let applicability_paths = if linked {
                &gate_applicability_paths
            } else {
                &all_changed_paths
            };
            if !crate::merge_gate::when_paths_match(&decl.when_paths, applicability_paths) {
                continue;
            }
            let (ok, output) =
                run_shell_command_sandboxed(&gate_root, &decl.command, &env, &gate_sandbox).await;
            gate_sandbox.check_cleanup()?;
            if !self.verify_after_gate(&reviewed_checkout, &snapshot, &mut gate_sandbox)? {
                return Ok(Some(MissionStatus::Blocked));
            }
            let rule_ids = gate_rule_ids.remove(&decl.id).unwrap_or_default();
            pack_gates.push(
                crate::pack::PackGate::from_run(&decl.id, &decl.command, ok, output)
                    .with_rule_ids(rule_ids),
            );
        }
        gate_sandbox.cleanup()?;
        drop(snapshot);
        // A valid pin cannot leave a gate id unresolved (checker_binding
        // resolved against this same list). Treat any corrupt duplicate or
        // hand-edited pin conservatively anyway.
        for (gate, rule_ids) in gate_rule_ids {
            prepared_standard_reports.push(crate::gate::GateReport {
                name: format!("standards-binding:{gate}"),
                kind: crate::gate::GateKind::Deterministic,
                outcome: crate::gate::GateOutcome::fail(
                    crate::gate::ArtefactRef::new(format!("approval-pinned gate `{gate}`"))
                        .with_detail("the pinned checker declaration was unavailable at execution"),
                )
                .with_rule_ids(rule_ids),
            });
        }
        prepared_standard_reports
            .extend(box_future(|| self.judge_standards_rules(&contextual_rules)).await?);

        let control_reports = if contract.iter().any(|a| a.negative_control.is_some()) {
            let repo = self.active_repo().clone();
            let paths = self.paths.clone();
            let assertions = contract.clone();
            let config = std::sync::Arc::new(self.state.config.clone());
            // Dropping the awaiting mission signals the admitted evaluator to
            // finish its bounded active case and stop before any further work.
            let cancellation = crate::contract_controls::CancellationGuard::default();
            let cancelled = cancellation.flag();
            tokio::task::spawn_blocking(move || -> Result<Vec<crate::gate::GateReport>> {
                let revision = repo.rev_parse("HEAD")?;
                Ok(crate::contract_controls::evaluate_cancellable(
                    &repo,
                    &paths,
                    &revision,
                    &assertions,
                    &config,
                    &cancelled,
                ))
            })
            .await
            .map_err(|error| {
                EngineError::Other(format!("negative-control evaluation task failed: {error}"))
            })??
        } else {
            Vec::new()
        };

        // The pipeline is scoped to this block: it is not Send (Box<dyn
        // Gate>), so it must be fully dropped before the next await below.
        let (mut floor_reports, pack_reports) = {
            let mut pipeline = crate::gate::GatePipeline::new();
            contract_gates::register_contract_gates(
                &mut pipeline,
                &contract,
                None,
                self.active_root(),
                &contract_shell,
            );
            let floor_gate_count = pipeline.len();
            for gate in pack_gates {
                pipeline.register(Box::new(gate));
            }
            for report in prepared_standard_reports {
                pipeline.register(Box::new(crate::standards_enforcement::PreparedGate::new(
                    report,
                )));
            }
            let final_gate_reports = pipeline.evaluate();
            let (floor, pack) = final_gate_reports.split_at(floor_gate_count);
            (floor.to_vec(), pack.to_vec())
        };
        // Controls are advisory contract evidence. Append only after the
        // pipeline split so they cannot become standards-pack enforcement.
        floor_reports.extend(control_reports);
        // First-class gate results (ticket gate-results-first-class-events,
        // KRZ-312): one gate.result event per evaluation, recorded for the
        // WHOLE ladder — floor then pack, concatenated back into pipeline
        // (registration) order so the per-section indices the helper assigns
        // run continuously across both. Unconditional, pass or fail: a
        // gate's silent green is exactly as invisible as its failure, and
        // replay reconstructs the ladder from these events alone. Record-
        // only; the advisory posture of both floors is unchanged.
        let ladder: Vec<crate::gate::GateReport> = floor_reports
            .iter()
            .chain(pack_reports.iter())
            .cloned()
            .collect();
        for kind in gate_results::gate_result_events(crate::gate::GateSurface::FinalGate, &ladder) {
            self.emit(kind)?;
        }
        let failed_gates = contract_gates::failed_gate_names(&floor_reports);
        if !failed_gates.is_empty() {
            self.emit_decision(
                &format!(
                    "contract gates (final gate): named gate(s) failed: {} — advisory only; \
                     command outcomes and findings above are unchanged",
                    failed_gates.join(", ")
                ),
                Some(contract_gates::render_gate_verdicts(&floor_reports)),
            )?;
        }
        // Ordinary (unlinked) pack gates remain advisory. Linked Flight
        // Rules reports are interpreted through D-B below.
        let ordinary_pack_reports: Vec<_> = pack_reports
            .iter()
            .filter(|report| report.outcome.rule_ids.is_empty())
            .cloned()
            .collect();
        if let Some(pack_name) = &pack_name {
            if !ordinary_pack_reports.is_empty() {
                let failed_pack = contract_gates::failed_gate_names(&ordinary_pack_reports);
                let summary = if failed_pack.is_empty() {
                    format!(
                        "pack `{}` gates (final gate): {} deterministic gate(s) passed — advisory only",
                        pack_name,
                        ordinary_pack_reports.len()
                    )
                } else {
                    format!(
                        "pack `{}` gates (final gate): named gate(s) failed: {} — advisory only; \
                         command outcomes and findings above are unchanged",
                        pack_name,
                        failed_pack.join(", ")
                    )
                };
                self.emit_decision(
                    &summary,
                    Some(contract_gates::render_verdict_block(
                        &format!("pack `{pack_name}` gates:"),
                        &ordinary_pack_reports,
                    )),
                )?;
            }
        }

        // Interpret linked checker failures through the exact lifecycle ×
        // level matrix. Advisory failures are recorded as findings but never
        // enter the blocking/fix loop. Enforced MUST failures enter it unless
        // a still-live D-I waiver matches this exact finding AND the current
        // affected-path diff.
        let linked_reports: Vec<_> = pack_reports
            .iter()
            .filter(|report| !report.outcome.rule_ids.is_empty())
            .cloned()
            .collect();
        let mut advisory_standard_findings = Vec::new();
        let mut waived_standard_rules = Vec::new();
        if let Some(pin) = standards_pin.as_ref() {
            for report in &linked_reports {
                if report.outcome.passed() {
                    continue;
                }
                for rule_id in &report.outcome.rule_ids {
                    let Some(rule) = standards_rules.iter().find(|rule| &rule.id == rule_id) else {
                        continue;
                    };
                    let detail = report
                        .outcome
                        .artefact
                        .detail
                        .as_deref()
                        .unwrap_or("checker failed without detail");
                    let finding = crate::standards_enforcement::failure_finding(
                        pin,
                        rule,
                        &scrub::scrub(&format!(
                            "checker `{}` failed for {} r{}: {detail}",
                            report.name, rule.id, rule.revision
                        )),
                    );
                    match crate::standards_enforcement::rule_mode(rule) {
                        crate::standards_enforcement::RuleMode::Absent => {}
                        crate::standards_enforcement::RuleMode::Advisory => {
                            advisory_standard_findings.push(finding)
                        }
                        crate::standards_enforcement::RuleMode::Authoritative => {
                            let waiver = crate::standards_waiver::active_waiver_for_finding(
                                self.active_repo(),
                                &enforcement_events,
                                &self.state.mission.id,
                                pin,
                                rule,
                                &finding,
                                &base,
                                "HEAD",
                                crate::timestamp::Timestamp::now(),
                            )?;
                            if let Some(waiver) = waiver {
                                waived_standard_rules.push((rule.id.clone(), waiver.seq));
                            } else {
                                findings.push(finding);
                            }
                        }
                    }
                }
            }
        }
        for (rule_id, waiver_seq) in waived_standard_rules {
            self.emit_decision(
                &format!(
                    "Flight Rules {rule_id}: failing enforced MUST covered by exact human waiver"
                ),
                Some(format!(
                    "standards.waiver.approved seq {waiver_seq} matches the pinned revision, \
                     checker finding fingerprint, affected paths, current diff digest, approval \
                     sequence, human authority surface, and expiry"
                )),
            )?;
        }
        if !linked_reports.is_empty() {
            self.emit_decision(
                &format!(
                    "Flight Rules final enforcement: {} checker verdict(s), {} blocking failure(s), {} advisory failure(s)",
                    linked_reports.len(),
                    findings
                        .iter()
                        .filter(|finding| finding.class == "standards-authoritative")
                        .count(),
                    advisory_standard_findings.len()
                ),
                Some(contract_gates::render_verdict_block(
                    "Flight Rules checkers:",
                    &linked_reports,
                )),
            )?;
        }
        if !advisory_standard_findings.is_empty() {
            let milestone_id = self
                .state
                .mission
                .milestones
                .last()
                .expect("a final gate has a milestone")
                .id
                .clone();
            for finding in advisory_standard_findings {
                self.emit(EventKind::ValidationFinding {
                    milestone_id: milestone_id.clone(),
                    run_id: crate::reducer::ENGINE_RUN_ID.to_string(),
                    finding,
                })?;
            }
        }

        // Pty-script assertions (ticket pty-functional-validation) are NOT
        // re-run at the final gate: their verdicts are validation-round
        // evidence (the functional validator judges them there, and every
        // milestone — the last included — passes through a round before the
        // gate). Surface the posture LOUDLY rather than letting the hard
        // gate's silence read as a re-check.
        let pty_assertion_ids: Vec<&str> = contract
            .iter()
            .filter(|a| a.check == AssertionCheck::PtyScript)
            .map(|a| a.id.as_str())
            .collect();
        if !pty_assertion_ids.is_empty() {
            self.emit_decision(
                "pty-script assertions not re-run at the final gate",
                Some(format!(
                    "assertion(s) {} are terminal-interactive validations executed at each \
                     milestone's validation round (transcripts referenced from \
                     validation.pty.transcript events); the final gate re-runs only command \
                     assertions, so their last round verdict stands",
                    pty_assertion_ids.join(", ")
                )),
            )?;
            // Missing evidence in the current round is non-waivable, even
            // if the same assertion passed against an earlier candidate.
            self.log.flush()?;
            let events = crate::event_log::read_events_checked(&self.paths)?;
            for assertion in unexecuted_pty_assertions(&contract, &events) {
                findings.push(pty_finding(assertion, true));
            }
            for assertion in failed_pty_assertions(&contract, &events) {
                findings.push(pty_finding(assertion, false));
            }
        }

        // agent-judgement assertions — one orchestrator verdicts turn.
        let judgement: Vec<&Assertion> = contract
            .iter()
            .filter(|a| a.check == AssertionCheck::AgentJudgement)
            .collect();
        if !judgement.is_empty() {
            findings.extend(box_future(|| self.judge_contract_assertions(&judgement)).await?);
        }

        if !self.check_final_review_checkout(&reviewed_checkout)? {
            return Ok(Some(MissionStatus::Blocked));
        }

        if findings.is_empty() {
            return box_future(|| self.complete_mission(&reviewed_checkout))
                .await
                .map(Some);
        }

        // Surface gate findings on the event feed (dashboard visibility),
        // attributed to the reserved engine run id since no validator session
        // exists behind them.
        let li = self.state.mission.milestones.len() - 1;
        let last_milestone_id = self.state.mission.milestones[li].id.clone();
        for finding in &findings {
            self.emit(EventKind::ValidationFinding {
                milestone_id: last_milestone_id.clone(),
                run_id: crate::reducer::ENGINE_RUN_ID.to_string(),
                finding: finding.clone(),
            })?;
        }

        // A missing manual attestation is intentionally human-as-MUST. It
        // is neither a code defect for a worker to chase nor a judgement a
        // model may waive. Park immediately with the one authorized command;
        // resuming after that event is recorded re-runs the exact checker.
        let manual_attestation_rules: Vec<String> = findings
            .iter()
            .filter_map(|finding| {
                finding
                    .rule
                    .as_ref()
                    .filter(|rule| rule.checker.as_deref() == Some("manual-attestation"))
                    .map(|rule| rule.id.clone())
            })
            .collect();
        if !manual_attestation_rules.is_empty() {
            let rules = manual_attestation_rules.join(", ");
            self.emit_decision(
                &format!("Flight Rules manual attestation required: {rules}"),
                Some(format!(
                    "Stop the mission runner, inspect the current diff, then record each positive human verdict with `kranz --mission {} standards attest --rule <id> --reason <reason>` and resume. Any relevant diff change invalidates the attestation.",
                    self.state.mission.id
                )),
            )?;
            self.emit(EventKind::MilestoneBlocked {
                block_context: Some(BlockContext::engine(BlockCause::Validation)),
                milestone_id: last_milestone_id,
                reason: format!(
                    "authorized manual attestation required for Flight Rules rule(s): {rules}"
                ),
            })?;
            return Ok(None);
        }

        // Command assertions and failing enforced Flight Rules MUSTs are not
        // waivable by model discretion. The latter have exactly one exception
        // channel: a pre-recorded, live standards.waiver.approved event,
        // consumed above. Refuse any ordinary conversion-turn waive that
        // names either class and synthesize fixes instead.
        let protected_subjects: std::collections::HashSet<String> = findings
            .iter()
            .filter(|f| f.class == "command-assertion" || f.class == "standards-authoritative")
            .map(|f| f.subject.clone())
            .collect();
        let all_findings = findings;
        match box_future(|| self.convert_findings(&last_milestone_id, &all_findings)).await? {
            FindingsConversion::Escalate { escalations, text } => {
                let subjects = escalations
                    .iter()
                    .map(|e| e.subject.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                let detail = escalations
                    .iter()
                    .map(|e| {
                        let evidence = all_findings
                            .iter()
                            .find(|f| f.subject == e.subject)
                            .map(|f| f.evidence.as_str())
                            .unwrap_or("");
                        format!("- {}: {}\n  evidence: {}", e.subject, e.diagnosis, evidence)
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                self.emit_decision(
                    &format!(
                        "final-gate command assertion(s) {subjects} appear author-broken \
                         (false negative); escalating to the operator with evidence attached"
                    ),
                    Some(format!("{detail}\n\n{text}")),
                )?;
                self.emit(EventKind::MilestoneBlocked {
                    block_context: Some(BlockContext::engine(BlockCause::ContractBug)),
                    milestone_id: last_milestone_id,
                    reason: format!(
                        "contract command assertion(s) {subjects} appear buggy (false \
                         negative) — command still fails but the requirement is verified met; \
                         evidence attached. Escalating to operator (gate-repair is a human \
                         decision, not a fix cycle)."
                    ),
                })?;
                Ok(None)
            }
            FindingsConversion::Waive { waived }
                if waived
                    .iter()
                    .all(|w| !protected_subjects.contains(w.subject.as_str())) =>
            {
                self.emit_waive_decision(&waived)?;
                // Report AFTER the waive decision (so the gate waiver is in
                // the replayed history) and BEFORE mission.completed.
                box_future(|| self.complete_mission(&reviewed_checkout))
                    .await
                    .map(Some)
            }
            FindingsConversion::Waive { waived } => {
                // Model waived a protected final-gate finding — refuse. Fix
                // every protected finding the waive covered (and any
                // other unwaived remainder is already handled by convert
                // synthesizing; here the waive emptied the set, so rebuild
                // from command findings only).
                let refuse_note = waived
                    .iter()
                    .filter(|w| protected_subjects.contains(w.subject.as_str()))
                    .map(|w| w.subject.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                self.emit_decision(
                    &format!(
                        "refused model waive of non-waivable final-gate finding(s): {refuse_note}; synthesizing fix feature(s)"
                    ),
                    Some(
                        waived
                            .iter()
                            .map(|w| format!("- {}: {}", w.subject, w.reason))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ),
                )?;
                let protected_only: Vec<&Finding> = all_findings
                    .iter()
                    .filter(|f| protected_subjects.contains(&f.subject))
                    .collect();
                let specs = synthesize_fix_specs(protected_only);
                if self.fix_cycle_exhausted(li) && !self.escalate_or_block(&last_milestone_id)? {
                    self.emit(EventKind::MilestoneBlocked {
                        block_context: Some(BlockContext::engine(BlockCause::FixCycleCap)),
                        milestone_id: last_milestone_id,
                        reason: format!(
                            "{} non-waivable final-gate finding(s) failed but the fix-cycle cap ({}) is reached",
                            specs.len(),
                            self.state.config.max_fix_cycles_per_milestone
                        ),
                    })?;
                    return Ok(None);
                }
                self.emit(EventKind::MilestoneValidating {
                    milestone_id: last_milestone_id,
                })?;
                self.emit_fix_features(
                    li,
                    specs,
                    &format!("fix non-waivable final-gate finding(s): {refuse_note}"),
                    refuse_note,
                )?;
                Ok(None)
            }
            FindingsConversion::Fix {
                specs,
                summary,
                text,
            } => {
                if self.fix_cycle_exhausted(li) && !self.escalate_or_block(&last_milestone_id)? {
                    self.emit_decision(
                        &format!(
                            "fix-cycle cap reached; {} fix feature(s) wanted for {last_milestone_id}: {summary}",
                            specs.len()
                        ),
                        Some(text),
                    )?;
                    self.emit(EventKind::MilestoneBlocked {
                        block_context: Some(BlockContext::engine(BlockCause::FixCycleCap)),
                        milestone_id: last_milestone_id,
                        reason: format!(
                            "{} final-gate finding(s) but the fix-cycle cap ({}) is reached",
                            all_findings.len(),
                            self.state.config.max_fix_cycles_per_milestone
                        ),
                    })?;
                    return Ok(None); // loop → blocked branch → Blocked
                }
                // Reopen the last milestone: milestone.validating makes the
                // following fixfeature.created bump fix_cycles and flip it
                // back to Active (reducer semantics) so the main loop picks
                // the fix features up.
                self.emit(EventKind::MilestoneValidating {
                    milestone_id: last_milestone_id,
                })?;
                self.emit_fix_features(li, specs, &summary, text)?;
                Ok(None)
            }
        }
    }

    // -----------------------------------------------------------------------
    // Completion report (roadmap M1)
    // -----------------------------------------------------------------------

    // Do not let one command alter the input to the next, even if a later
    // command would restore the checkout before the final fingerprint.
    fn verify_after_gate(
        &mut self,
        before: &validator_integrity::CheckoutFingerprint,
        snapshot: &validator_snapshot::GateSnapshot,
        sandbox: &mut crate::command_exec::GateSandbox,
    ) -> Result<bool> {
        if let Err(error) = snapshot.verify() {
            sandbox.cleanup()?;
            self.block_final_drift(format!("cannot verify command checkout: {error}"))?;
            return Ok(false);
        }
        let verified = self.check_final_review_checkout(before);
        if !matches!(verified, Ok(true)) {
            sandbox.cleanup()?;
        }
        verified
    }

    /// Require final gates and lesson preparation to preserve the reviewed
    /// checkpoint. Any drift starts a fresh, durable validation epoch.
    fn check_final_review_checkout(
        &mut self,
        before: &validator_integrity::CheckoutFingerprint,
    ) -> Result<bool> {
        // Worker checkpoints commit their retained work. A clean baseline is
        // necessary: status lines cannot distinguish two edits to the same
        // already-dirty path, and uncommitted work has no commit identity.
        let detail = if !before.status.trim().is_empty() {
            "the reviewed checkout has uncommitted changes; checkpoint them before review".into()
        } else {
            match validator_integrity::CheckoutFingerprint::capture_final(
                self.active_repo(),
                &self.state.mission,
            ) {
                Ok(after) => match before.drift(&after) {
                    Some(drift) => drift.summary(),
                    None => match self.active_repo().is_clean_tracked_strict() {
                        Ok(true) => return Ok(true),
                        Ok(false) => "index flags hide the reviewed checkout's contents".into(),
                        Err(error) => format!("cannot verify reviewed index: {error}"),
                    },
                },
                Err(error) => format!("cannot verify checkout identity: {error}"),
            }
        };
        self.block_final_drift(detail)?;
        Ok(false)
    }

    fn block_final_drift(&mut self, detail: String) -> Result<()> {
        let milestone_id = self
            .state
            .mission
            .milestones
            .last()
            .ok_or_else(|| EngineError::InvalidState("no final milestone".into()))?
            .id
            .clone();
        // Start a new review epoch before parking. This survives resume and
        // prevents a subsequent skip or final-gate retry from borrowing the
        // pre-mutation reviewer runs, even after the offending gate is fixed.
        self.emit(EventKind::MilestoneValidating {
            milestone_id: milestone_id.clone(),
        })?;
        let reason = format!(
            "final validation changed the reviewed checkout ({detail}); rerun required review"
        );
        if self
            .state
            .mission
            .reviewer_independence
            .is_some_and(|policy| !policy.is_empty())
        {
            return self.block_reviewer_independence(&milestone_id, reason);
        }
        self.emit_decision(&reason, None)?;
        self.emit(EventKind::MilestoneBlocked {
            milestone_id,
            block_context: Some(BlockContext::engine(BlockCause::ContractBug)),
            reason,
        })
    }

    /// Complete the mission: capture at most one cross-mission lesson, note
    /// whether one was captured (or NONE) on the event feed, then write and
    /// commit the completion report — with the lesson files (if any) folded
    /// into the SAME report commit — and finally emit `mission.completed`.
    ///
    /// Both callers (findings-empty and all-waived at the final gate) must
    /// go through this single path so the capture turn runs exactly once,
    /// only at completion. After checking mandatory review evidence, artifact
    /// capture is best-effort: a capture or commit failure must never prevent
    /// completion of a mission that already passed its final gate.
    pub(super) async fn complete_mission(
        &mut self,
        reviewed_checkout: &validator_integrity::CheckoutFingerprint,
    ) -> Result<MissionStatus> {
        if !self.check_completion_review(None)?
            || !self.check_final_review_checkout(reviewed_checkout)?
        {
            return Ok(MissionStatus::Blocked);
        }
        if let Err(error) = self.verify_plan_records(&reviewed_checkout.head) {
            self.block_final_drift(format!("cannot validate approved plan records: {error}"))?;
            return Ok(MissionStatus::Blocked);
        }
        let lesson = box_future(|| self.prepare_lesson()).await;
        if !self.check_final_review_checkout(reviewed_checkout)? {
            return Ok(MissionStatus::Blocked);
        }
        // Bind prepared bytes, never text read back from a worker-writable path.
        let prepared_digest = lesson
            .as_ref()
            .ok()
            .and_then(Option::as_ref)
            .map(|lesson| crate::standards_waiver::sha256_hex(lesson.body.as_bytes()));
        let lesson_paths = lesson
            .and_then(|lesson| {
                lesson
                    .map(|lesson| self.write_prepared_lesson(&lesson))
                    .transpose()
            })
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "lesson capture failed; completing without a lesson");
                None
            });
        match &lesson_paths {
            Some(paths) => self.emit_decision(
                &format!("cross-mission lesson captured ({} file(s))", paths.len()),
                None,
            )?,
            None => self.emit_decision("no cross-mission lesson captured", None)?,
        }
        // One engine-owned metadata commit may follow the verified source.
        // Bind it to its single parent and the exact report/lesson paths.
        let paths = self.active_paths();
        let mut allowed = lesson_paths.clone().unwrap_or_default();
        allowed.push(paths.report_file());
        allowed.push(paths.missions_dir().join("index.md"));
        let lesson_digest = prepared_digest.filter(|_| lesson_paths.is_some());
        let report_tip = self.write_mission_report(lesson_paths);
        let repo = self.active_repo();
        let candidate =
            validator_integrity::CheckoutFingerprint::capture_final(repo, &self.state.mission)?;
        let tip = &candidate.head;
        let branch = &self.state.mission.mission_branch;
        if repo.branch_tip(branch)? != *tip
            || (tip != &reviewed_checkout.head
                && (!repo.has_only_parent(tip, &reviewed_checkout.head)?
                    || repo
                        .changed_paths(&reviewed_checkout.head, tip)?
                        .iter()
                        .any(|path| !allowed.contains(&repo.root().join(path)))))
            || !self.check_final_review_checkout(&candidate)?
        {
            if self.state.mission.status != MissionStatus::Blocked {
                self.block_final_drift("unexpected report commit or mission branch".into())?;
            }
            return Ok(MissionStatus::Blocked);
        }
        if !box_future(|| self.external_completion_checks(None)).await? {
            return Ok(MissionStatus::Blocked);
        }
        // Structured human questions (ticket
        // structured-human-question-events): questions do not park the run
        // loop, so an ask can still be open here — a completed mission makes
        // every one moot. Clear them so the projection never shows a
        // "your move" on a mission that can no longer act on it.
        self.clear_open_questions("mission completed", |_| true)?;
        // Seal the commit the gates and validators accepted, so the merge can
        // refuse a mission branch that moves after this point.
        if !self.check_final_review_checkout(&candidate)? {
            return Ok(MissionStatus::Blocked);
        }
        if self.repo.branch_tip(&self.state.mission.mission_branch)? != *tip {
            self.block_final_drift("mission branch moved before sealing".into())?;
            return Ok(MissionStatus::Blocked);
        }
        if let Some(digest) = lesson_digest
            .filter(|_| report_tip.as_ref() == Some(tip) && tip != &reviewed_checkout.head)
        {
            let path = format!(".kranz/lessons/{}.md", self.state.mission.id);
            if self
                .active_repo()
                .show_file(tip, &path)
                .ok()
                .flatten()
                .is_some_and(|blob| crate::standards_waiver::sha256_hex(&blob) == digest)
            {
                self.emit_decision(crate::judgement::LESSON_DIGEST_DECISION, Some(digest))?;
            }
        }
        self.emit_decision(
            &format!("{}{tip}", crate::merge::VALIDATED_TIP_DECISION),
            None,
        )?;
        self.emit(EventKind::MissionCompleted {})?;
        Ok(MissionStatus::Complete)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_shell_recorded_in_final_gate_failing_finding() {
        let evidence = command_failed_evidence("sh", "exit 1", "");
        assert!(
            evidence.contains("shell: sh"),
            "expected the shell label in the failing-finding evidence: {evidence}"
        );
        let finding = Finding {
            command_outcome: None,
            subject: "a1".to_string(),
            severity: "critical".to_string(),
            evidence,
            suggested_fix: String::new(),
            class: "command-assertion".to_string(),
            rule: None,
        };
        assert!(finding.evidence.contains("shell: sh"));
        assert_eq!(finding.class, "command-assertion");
    }

    #[cfg(unix)]
    fn failed_output_final_plan(command: &str, timeout_secs: Option<u64>) -> Plan {
        Plan {
            goal: "g".into(),
            validation_contract: vec![Assertion {
                id: "a-cmd".to_string(),
                statement: "command runs".to_string(),
                check: AssertionCheck::Command,
                command: Some(command.to_string()),
                milestone: None,
                negative_control: None,
                timeout_secs,
                pty_script: None,
            }],
            milestones: vec![PlanMilestone {
                title: "m".into(),
                features: vec![PlanFeature {
                    title: "f".into(),
                    spec: "s".into(),
                    validation_criteria: vec![],
                }],
            }],
            considered_alternatives: None,
            command_grants: vec![],
            touch_set: vec!["delivered.txt".to_string()],
            standards_manifest: None,
            reviewer_independence: None,
        }
    }

    /// Drives a fresh mission through approval and one milestone completion
    /// so the test can call `final_gate()` with a single failing command
    /// assertion pending. Returns the owning `TempDir` alongside the engine
    /// so the repo it points at outlives the caller's use of `engine`.
    #[cfg(unix)]
    fn failed_output_final_engine(
        command: &str,
        timeout_secs: Option<u64>,
    ) -> Option<(tempfile::TempDir, MissionEngine)> {
        let (dir, root) = crate::orchestrator::tests::lessons_test_repo()?;
        let fix_decision = serde_json::json!({
            "fixFeatures": [{
                "title": "fix a-cmd",
                "spec": "repair the a-cmd contract command",
                "validationCriteria": ["a-cmd passes"]
            }],
            "waived": [],
            "summary": "fix the failing command assertion"
        })
        .to_string();
        let backend: Arc<dyn AgentBackend> =
            Arc::new(crate::backend_mock::MockBackend::with_scripts(vec![
                crate::judgement::lesson_orch_script(&fix_decision),
            ]));
        let mut engine =
            MissionEngine::create(backend, &root, "goal", MissionConfig::default()).unwrap();
        engine
            .approve_plan(failed_output_final_plan(command, timeout_secs))
            .unwrap();
        engine.primary_branch_at_start = Some("main".into());
        engine.active_tree = Some(engine.setup_mission_worktree().unwrap());
        engine
            .emit(EventKind::MilestoneStarted {
                milestone_id: "ms-1".into(),
                start_sha: engine.active_repo().head_sha().unwrap(),
            })
            .unwrap();
        let delivered = engine.active_root().join("delivered.txt");
        std::fs::write(&delivered, "real deliverable\n").unwrap();
        let revision = engine
            .active_repo()
            .commit_paths(&[&delivered], "[f-1-1] deliver")
            .unwrap();
        engine
            .emit(EventKind::FeatureCompleted {
                feature_id: "f-1-1".into(),
                commits: vec![revision],
            })
            .unwrap();
        engine
            .emit(EventKind::MilestoneCompleted {
                milestone_id: "ms-1".into(),
                tag: None,
                tag_commit: None,
                retagged_from: None,
                stale_tag: None,
            })
            .unwrap();
        Some((dir, engine))
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn final_gate_build_starts_without_worker_ignored_files_and_discards_its_own() {
        let command = "test -f delivered.txt && test ! -e target/worker-file && \
                       mkdir -p target && echo built > target/check-file";
        let Some((_dir, mut engine)) = failed_output_final_engine(command, None) else {
            return;
        };
        let repo = engine.active_repo();
        let exclude = repo.git_common_dir().unwrap().join("info/exclude");
        std::fs::write(exclude, "target/\n").unwrap();
        let target = repo.root().join("target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("worker-file"), "fixture").unwrap();
        let before = repo.list_worktrees().unwrap().len();
        assert_eq!(
            engine.final_gate().await.unwrap(),
            Some(MissionStatus::Complete)
        );
        assert_eq!(
            std::fs::read(target.join("worker-file")).unwrap(),
            b"fixture"
        );
        assert!(!target.join("check-file").exists());
        assert_eq!(engine.active_repo().list_worktrees().unwrap().len(), before);
        engine.teardown_mission_worktree();
    }

    #[cfg(unix)]
    fn failed_output_final_command_finding(engine: &MissionEngine) -> Finding {
        EventLog::read_events(&engine.paths.events_file())
            .unwrap()
            .into_iter()
            .find_map(|e| match e.kind {
                EventKind::ValidationFinding { finding, .. } if finding.subject == "a-cmd" => {
                    Some(finding)
                }
                _ => None,
            })
            .expect("a command-assertion finding was emitted")
    }

    #[cfg(unix)]
    fn failed_output_final_command_result(
        engine: &MissionEngine,
    ) -> crate::command_result::ContractCommandResult {
        EventLog::read_events(&engine.paths.events_file())
            .unwrap()
            .into_iter()
            .find_map(|e| match e.kind {
                EventKind::ContractCommandResult { result, .. }
                    if result.assertion_id == "a-cmd" =>
                {
                    Some(result)
                }
                _ => None,
            })
            .expect("a contract.command.result event was emitted")
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn failed_output_final_exit_code_and_artefact() {
        let Some((_dir, mut engine)) =
            failed_output_final_engine("printf 'FAILED-TEST-LINE\\n' >&2; exit 3", None)
        else {
            return;
        };
        engine.final_gate().await.unwrap();
        // A failed final gate keeps the mission worktree; the test owns it.
        engine.teardown_mission_worktree();

        let finding = failed_output_final_command_finding(&engine);
        let outcome = finding
            .command_outcome
            .clone()
            .expect("finding carries a command outcome");
        assert_eq!(outcome.exit_code, Some(3));
        assert!(!outcome.timed_out);
        let artefact_ref = outcome
            .artefact_ref
            .clone()
            .expect("finding carries an artefact ref");
        let rel = artefact_ref
            .strip_prefix("file:")
            .expect("artefact ref is a file: reference");
        let artefact_path = engine.paths.mission_dir().join(rel);
        assert!(
            artefact_path.exists(),
            "expected the kept output artefact to exist at {artefact_path:?}"
        );
        let contents = std::fs::read_to_string(&artefact_path).unwrap();
        assert!(contents.contains("FAILED-TEST-LINE"), "{contents}");

        let result = failed_output_final_command_result(&engine);
        assert_eq!(result.artefact_ref, Some(artefact_ref));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn failed_output_final_timed_out() {
        let Some((_dir, mut engine)) = failed_output_final_engine("sleep 5", Some(1)) else {
            return;
        };
        engine.final_gate().await.unwrap();
        // A failed final gate keeps the mission worktree; the test owns it.
        engine.teardown_mission_worktree();

        let finding = failed_output_final_command_finding(&engine);
        let outcome = finding
            .command_outcome
            .expect("finding carries a command outcome");
        assert!(outcome.timed_out);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn failed_output_final_printed_nothing() {
        let Some((_dir, mut engine)) =
            failed_output_final_engine("out=$(echo hidden); false", None)
        else {
            return;
        };
        engine.final_gate().await.unwrap();
        // A failed final gate keeps the mission worktree; the test owns it.
        engine.teardown_mission_worktree();

        let finding = failed_output_final_command_finding(&engine);
        let outcome = finding
            .command_outcome
            .expect("finding carries a command outcome");
        assert!(outcome.printed_nothing);
        assert!(
            finding.evidence.contains("printed nothing"),
            "{}",
            finding.evidence
        );
    }
}
