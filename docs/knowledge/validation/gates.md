---
title: Mission gates and deterministic safety nets
owner: agent
freshness: check-on-touch
last_verified: 2027-01-01
verified_against:
  - crates/engine/src/build_output.rs
  - crates/engine/src/config.rs
  - crates/engine/src/git_ops.rs
  - crates/engine/src/validator_snapshot.rs
  - crates/engine/src/validator_integrity.rs
  - crates/engine/src/disk_footprint.rs
  - crates/engine/src/contract_standard_gates.rs
  - crates/engine/src/report_render.rs
  - docs/notes/contract-standard-gates.md
  - crates/engine/src/command_output.rs
  - crates/engine/src/permissions.rs
  - crates/engine/src/contract_timeout.rs
  - crates/engine/src/contract_lint.rs
  - crates/engine/src/contract_scope.rs
  - crates/acp/src/lib.rs
  - docs/scoping/shared-acp-client.md
  - crates/engine/src/container_egress.rs
  - crates/engine/src/orchestrator/live_permissions.rs
  - crates/engine/src/review_packet.rs
  - crates/engine/tests/review_packet_test.rs
  - crates/engine/tests/gate_input_builder_test.rs
  - crates/engine/tests/gate_evaluator_test.rs
  - crates/server/tests/server_test.rs
  - crates/engine/src/acp_worker.rs
  - crates/engine/src/acp_resources.rs
  - crates/engine/src/acp_worker/tests.rs
  - crates/engine/src/acp_worker/tests/qualification.rs
  - crates/engine/src/acp_container/qualification_workload.py
  - crates/engine/src/gate_evaluation/subprocess.rs
  - crates/engine/src/backend_acp.rs
  - crates/engine/examples/acp_compat_probe.rs
  - crates/engine/examples/acp_compat_probe/tool_fixture.rs
  - scripts/check-acp-tool-probe.py
  - scripts/check-acp-probe.py
  - crates/engine/src/acp_container.rs
  - crates/engine/src/acp_container/tests.rs
  - crates/engine/src/acp_container/supervisor_resources.py
  - crates/engine/src/acp_container/resource_peer.py
  - crates/engine/src/acp_container/peer.py
  - crates/engine/src/orchestrator/external_gates.rs
  - crates/engine/src/gate_evaluation/driver.rs
  - crates/engine/src/gate_evaluation/lifecycle.rs
  - crates/engine/src/reviewer_independence.rs
  - crates/engine/src/sandbox_container.rs
  - AGENTS.md
  - crates/engine/src/orchestrator.rs
  - crates/engine/src/orchestrator/finalization.rs
  - crates/engine/src/command_exec.rs
  - crates/engine/src/contract_shell.rs
  - crates/engine/src/contract_gates.rs
  - crates/engine/src/contract_controls.rs
  - crates/engine/src/contract_controls/pair.rs
  - crates/engine/src/contract_controls/readback.rs
  - crates/engine/src/contract_controls_pair_tests.rs
  - crates/engine/src/agent_env.rs
  - crates/engine/src/merge.rs
  - crates/engine/src/merge_gate.rs
  - crates/engine/src/scrub.rs
  - crates/engine/src/contract_sweep.rs
  - crates/engine/src/event_log.rs
  - crates/engine/src/runner.rs
  - crates/engine/src/judgement.rs
  - crates/cli/src/commands.rs
  - crates/cli/src/exec.rs
  - crates/engine/src/knowledge.rs
  - crates/engine/src/test_capability.rs
  - .github/workflows/ci.yml
  - scripts/check-rust-notices.sh
  - scripts/check-package-licenses.sh
  - scripts/package-release.py
  - scripts/audit-operator-markers.py
  - docs/tickets.md
  - crates/engine/src/git_ops.rs
  - crates/engine/src/command_result.rs
  - crates/engine/src/contract_command_triggers.rs
  - crates/engine/src/findings.rs
  - crates/engine/src/reducer.rs
  - crates/engine/src/pack.rs
  - docs/pack-contract.md
---

Rechecked 2027-01-01 (UTC) against the working-tree pack digest in `pack/integrity.rs`, wired into `orchestrator.rs`, `runner.rs` and `finalization.rs`. A pack loaded from disk (absolute, or not tracked at the mission's base) is digested at run start as an engine decision. Each worker and validator spawn refuses a pack that no longer matches, and the final gate parks the mission on a `Validation` block before any gate or assertion runs. Tracked packs are unaffected: they still load from the pinned base. Details are in `docs/pack-contract.md`.

Rechecked 2026-12-31 (UTC) against the audit's Medium fixes in `config.rs`, `git_ops.rs`, `orchestrator.rs`, `reducer.rs`, `review_packet.rs` and `runner.rs`. The review packet takes the plan in force from the first `plan.approved` or a later revision. The gates described here are unchanged.

Rechecked 2026-12-31 (UTC) against the pre-release audit fixes. The merge pin reads the validated tip from engine-written decisions only and fails on a malformed latest record. A partial waiver granted alongside fix features is recorded as a decision. With `localModel` set, the worker's fallback model must still meet the worker floor unless the operator allowed a lower one. Resume validates any local role against the current allowed hosts. The gates described here are unchanged.

Rechecked 2026-12-29 (UTC) against `crates/engine/src/config.rs` and
`crates/engine/src/orchestrator.rs`. A role on the local backend can send an
optional `localModel` in place of `model`. Validator routing, the
fix-cycle cap and tier escalation are unchanged. The gates described here
are unchanged.

Rechecked 2026-12-28 (UTC) for 0.7.1. Git handoff checks the exact destination and rejects remote aliases. The launcher closes the Windows plan reader before cleanup. The validation gates and their authority are unchanged.

Rechecked 2026-12-27 (UTC) against the Beta 7 security audit remediation across `git_ops.rs`, `config.rs`, `validator_snapshot.rs`, `container_egress.rs`, `acp_container.rs`, `command_exec.rs`, `contract_controls/readback.rs`, `scrub.rs`, `event_log.rs`, `orchestrator.rs`, `orchestrator/finalization.rs`, `orchestrator/external_gates.rs`, `orchestrator/live_permissions.rs`, `pack.rs`, and `cli/src/commands.rs`. The gate architecture and contracts in this note still hold.

Rechecked 2026-12-27 (UTC) against `scripts/check-rust-notices.sh`: the notices check now retries a failed upstream license fetch up to four times and fails if every attempt fails. What it checks and rejects is unchanged, and the statements in this note still hold.

Rechecked 2026-12-26 (UTC) against the security audit fixes in this release: macOS gates lose Keychain, Mach registration, IOKit and default pseudo-terminal access (`gatePty` or a `pty-script` contract grants it), every profile denies the clipboard, `runs/pty-transcripts` is session-denied, planning prompts fence repository knowledge and lessons, `workspace.provider` is operator-only, the Slack bridge no longer falls back to a sole healthy repository, and event log appends check the lock holder's token. The statements in this note still hold.

Rechecked 2026-12-26 (UTC) against `crates/engine/src/orchestrator.rs`,
`report_render.rs` and `review_packet.rs`. Approval-time negative
controls run without `contractEnvPassthrough` values, like the contract
lint. `plan.md` and the review packet show a pty-script assertion's
command and steps. The gates described here are unchanged.

Rechecked 2026-12-24 (UTC) against
`crates/engine/src/validator_snapshot.rs`. The non-Unix snapshot walk now
opens each directory without following links. The gates described here are
unchanged.

Rechecked 2026-12-24 (UTC) against `crates/engine/src/contract_gates.rs`.
The vacuous-filter score changed from a closure to an eager value for a
compiler lint. The gates described here are unchanged.

Rechecked 2026-12-22 (UTC). Release verification requires private markers.
The historical exception is bound to the reviewed file versions, byte
ranges, snapshots and direct refs. The current tree has no such exception.

Rechecked 2026-12-13 (UTC). CI runs the domain lint reader against
local Git fixtures using the binary built for knowledge refresh. The server
tests cover the WebSocket frame, message and session limits over TCP.
Credential isolation tests keep the same assertions with static messages.
The workspace gate requirements are unchanged.

Rechecked 2026-12-12 (UTC). A due terminal assertion needs a verdict
from the current round. An earlier pass cannot cover skipped or failed
setup. The script deadline includes setup. An unconfirmed cleanup
preserves the command result and stops subsequent commands.

Rechecked 2026-12-12 (UTC) against the final and external gate paths,
contract output capture, container cleanup and Git history scanning.
The sections below distinguish local repair feedback from the checks
required before publication.

Rechecked 2026-12-10 (UTC) against the tree-size walk change in
`disk_footprint.rs`: the walk now holds pending child directories as names
instead of open handles, so open directory handles are bounded by tree
depth rather than by how many siblings a directory has, and it reports
`complete: false` whenever any directory it found could not be opened or
listed, or an existing root could not be opened — not only when the
deadline or entry cap was hit. A missing root is still `{bytes: 0, complete:
true}`, and a directory that vanishes mid-walk is skipped without marking
the walk incomplete. No gate, gate order, or verdict changed — the
footprint record and the build-output "removed" size simply render "at
least ..." more honestly.

Rechecked 2026-12-10 (UTC) against the build-output-dirs hardening in
`build_output.rs`, `config.rs` and `git_ops.rs`: `buildOutputDirs` entry
validation now also refuses a backslash, removal now refuses an entry whose
on-disk spelling differs from the entry, and the tracked-file count is now
a literal, case-insensitive pathspec over the exact path rather than a bare
`ls-files` argument. None of this changes a gate, gate order, or verdict —
the reclaim step described below is still not itself a gate.

Rechecked 2026-12-08 (UTC) against the build-output reclaim step
(`orchestrator.rs`'s `reclaim_build_output`, which wires the pre-existing
`build_output.rs` into the milestone boundaries): at
milestone start and at the top of each validation round, when
operator-configured `buildOutputDirs` is non-empty, the active tree is the
mission's own integration worktree, and measured free space is below
`diskFloorBytes + buildOutputMarginBytes`, the engine removes the
configured build output before `record_disk_footprint` runs, so the
disk-floor check right after it measures post-removal free space. No gate,
gate order, or verdict changed — the reclaim is not itself a gate and
cannot produce a finding; it only changes what free-space figure the
existing floor check sees. See `architecture/mission-pipeline.md` and
`decisions/inviolable-invariants.md`.

Rechecked 2026-12-07 (UTC) against the disk-floor resume change
(`orchestrator.rs`'s `handle_blocked`, `disk_footprint.rs`,
`escalation_metrics.rs`): a milestone blocked with the typed cause
engine/disk is re-measured on the next run and continues once free space is
back at or above the live `diskFloorBytes` floor, without consuming a fix
cycle, without a worker respawn, and without counting as an operator
intervention; the engine records the measured free space and floor as an
`orchestrator.decision`. No gate, gate order or verdict rule changed; every
other block still reaches `MilestoneBlocked` and waits for guidance as
described below. See `architecture/mission-pipeline.md`.

Rechecked 2026-12-07 (UTC): added the approval-only `uncovered-standard-gate`
report (`contract_standard_gates.rs`, new) to the named-gate list below. It
compares the contract's `command` assertions against an operator-configured
`standardGates` list and records which configured gates no assertion covers;
advisory, recorded only after `plan.approved`, never registered through the
`GatePipeline` so it never reaches the final gate or pack surfaces. See
[docs/notes/contract-standard-gates.md](../../notes/contract-standard-gates.md)
for the matching rule and the decision not to re-run the comparison at the
final gate. No other gate, order, or verdict rule changed.

Rechecked 2026-12-06 (UTC) against the four trust-source changes: the empty-deliverable gate in `finalization.rs` now also fails a mission whose net diff `base_sha..HEAD`, excluding mission-record paths, is empty even though non-meta commits exist; a tracked repo-relative `packDir` is now read at the pinned `base_sha` via `pack::load_for_config_at_ref` for run start, worker/validator prompts and the final gate's pack gates, with absolute and untracked packs still loading from disk; and engine-written `orchestrator.decision` events no longer clear queued operator messages — only the consult and blocked-milestone turns consume what their prompt showed. See `docs/pack-contract.md` and `docs/notes/empty-deliverable-safety-net.md`. No gate order or verdict rule changed beyond what is described here.

Rechecked 2026-12-06 (UTC): the "Harness-fault blocks in milestone rounds"
section was checked against `contract_command_triggers.rs` (new, for
`tag_command_assertion_findings`, `immediate_trigger`,
`same_failure_after_fix` and `harness_fault_block_reason`), against the
milestone validation round in `orchestrator.rs`, against the `commandBroken`
route in `findings.rs`, and against `ensure_contract_extends` in
`reducer.rs`; the section's claims still match the code.

Rechecked 2026-12-04 (UTC): the commit landing this note's changes recorded
at 2026-12-04 UTC (past midnight), after the previous recheck below was
dated in local time; nothing further changed.

Rechecked 2026-12-03 (UTC) against `command_output.rs` (new), `command_exec.rs`,
`sandbox.rs`/`permissions.rs`, `types.rs`, `command_result.rs`, `orchestrator.rs`/
`orchestrator/finalization.rs`, `findings.rs`, `contract_gates.rs`,
`contract_sweep.rs`, `event_log.rs`, `runner.rs`, `judgement.rs` and
`sandbox_container.rs`: on a non-pass contract `command` assertion, the engine
now keeps a scrubbed, 64-KiB-per-stream tail of that run's stdout/stderr
under `runs/contract-output/`, denied to worker/validator sandboxes;
`Finding` gained an engine-written-only `commandOutcome`, cleared from any
validator-supplied report (`runner.rs`); `contract.command.result` gained
`artefactRef`; and a new advisory `swallowed-output` gate was added to
`contract_gates.rs`. Documented above in "Kept output of failed contract
commands" and the named-gate list. The anti-vacuity recipe above and in
AGENTS.md rule 5 was also rewritten to the visible form that prints its
captured output and checks `cargo`'s own exit status.

Rechecked 2026-12-03 (UTC) against the serve hardening change in `crates/cli/src/commands.rs`: `kranz serve` and `kranz release` refuse a token passed on the command line and read it from `--token-file`, `--read-token-file`, `KRANZ_TOKEN` or `KRANZ_READ_TOKEN`, and serve prints token values only with `--show-tokens`. No gate, gate order or gate signal policy changed.

Rechecked 2026-11-27 (UTC) against `command_result.rs`: every validation-round, not-yet-due and final-gate contract command now also emits an audit-only `contract.command.result` event carrying the exit code or signal, a could-not-start/timed-out marker, the duration, scrubbed byte-bounded stdout/stderr tails and a failure digest. No gate changed: the event drives no verdict.

Rechecked 2026-11-27 (UTC) against the worker deny-grant change in `orchestrator.rs`: a worker is offered a grant to lift a deny rule only for the command whose denial stopped its session (`RunOutcome.stopping_denied_command`), and otherwise the engine records one decision and the run goes to the normal judgement and respawn budget. Nothing this note states changed.

Rechecked 2026-11-25 (UTC) against the milestone tag change (`milestone_tag.rs`, `git_ops.rs`, `orchestrator.rs`, `events.rs`): a milestone completed again after a reopen moves its local `kranz/<mission>/<milestone>` tag to the commit that passed, and `milestone.completed` gained optional `tagCommit`, `retaggedFrom` and `staleTag` fields. No gate changed: tagging runs after the milestone's checks pass and never decides a verdict.

Rechecked 2026-11-24 (UTC) against a test-only change in `contract_lint.rs`: the lint timeout summary test gives its second run its own scratch directory, so the copied Windows sleep fixture is not overwritten while still open. No gate behaviour changed.

Rechecked 2026-11-23 (UTC) against the fix-id change: `findings.rs` picks a fix feature's id cycle as the next free one on the milestone (`next_fix_cycle`), so a repair or a tier escalation no longer reuses an id; `orchestrator.rs` gained comments and tests only. No gate changed.

Rechecked 2026-11-22 (UTC) against `contract_scope.rs`: the `#[allow(dead_code)]` lines on `due_index` and `is_due` are removed, since the validation round calls both. No gate changed.

Rechecked 2026-11-21 (UTC) against the worker `git stash` deny: `docs/design.md` lists `Bash(git stash*)` in the worker deny set and says how each backend matches a deny rule on a compound command line; `backend_acp.rs` and `backend_acp/terminals.rs` gained tests only. No gate changed.

Rechecked 2026-11-19 (UTC): added the "Milestone-scoped assertions" section
below, describing `contract_scope.rs`'s due-at rule — an assertion may name a
plan milestone, approval/revision refuse an unknown or ambiguous title and
revisions may not change it, a not-yet-due assertion still runs each round
but is recorded via `validation.assertion.notdue`/`validation.finding.notdue`
instead of blocking, and the final gate runs every assertion regardless.

Rechecked 2026-11-18 (UTC) against `AGENTS.md`'s Even G2 command line now runs `scripts/check-npm-audit.py` in place of `npm audit --audit-level=high`, the same check CI runs. No gate changed.

Rechecked 2026-11-17 (UTC) against the npm advisory check in `.github/workflows/ci.yml`: the dashboard and Even G2 jobs run `scripts/check-npm-audit.py` in place of `npm audit --audit-level=high`. High and critical advisories still fail; the script carries a dated list of waived advisory ids, which never applies to a dependency that ships. No mission gate changed.

Rechecked 2026-11-17 (UTC) against the grant wait and stall record in `orchestrator.rs`: the feature-range secret scan's respawn check now subtracts the same credit as the judgement respawn check (grant re-runs, plus one run per feature that ended with its command moved to the background). The grant wait before deny-default is configurable (`grantRequestTimeoutSecs`). No gate, its order or its failure mode changed.

Rechecked 2026-11-17 (UTC) against the temp-directory cleanup. `.github/workflows/ci.yml`: the Ubuntu and macOS workspace test steps now build the tests, run them with a temp directory of their own, and fail through `scripts/check-test-temp-leftovers.py` if a passing run left anything in it; the Windows step is unchanged. `runner.rs`, `readback.rs` and `orchestrator.rs`: a session's scratch home is removed after its hook records are folded into the log, so the `hook.gate.fired` evidence is unchanged. `git_ops.rs` and `commands.rs`: `kranz abandon` and `kranz clean` remove a mission's worktrees that hold only committed files, and print what they removed, kept or left alone. The two ACP probe scripts cited here changed earlier only to remove their working directory at exit; the `sourceSha256` values under `docs/compatibility/acp/` are dated receipts of the scripts as they were when each proof ran, nothing compares them with the tree, and they are not expected to match it. No gate, verdict or consent rule changed.

Rechecked 2026-11-17 (UTC) against a test move in `command_exec.rs`, `appcontainer_windows.rs` and `.github/workflows/ci.yml`: the contained contract-shell checks (the `cmd.exe` quoting check and the Git `sh` attempt that prints `KRANZ_WINDOWS_SH_CONTAINED=`) now run inside the CLI's AppContainer normal-gate self test, because the AppContainer launcher is the `kranz` binary itself. No shell selection, containment rule or gate behaviour changed.

Rechecked 2026-11-16 (UTC) against the Windows contract-shell change: on Windows an uncontained contract command runs under Git for Windows' POSIX `sh` when it resolves outside every worker-writable root, and under `cmd.exe` otherwise. `cmd.exe` now receives the command text unencoded. Validation-round lines, final-gate command findings and the plan.md lint section carry a `shell:` label, and a fifth named contract gate, `host-shell-syntax`, is advisory. See "Which shell runs a contract command" below. Unix behaviour, gate commands and verdict rules are unchanged.

Rechecked 2026-11-16 (UTC) against the Windows first-run fixes: the review packet JSON gains `schemaVersion`, `missionStatus` and `nativeChecks`, which list recorded native gate results as data and still do not claim a current pass. The event-log change is the Windows lock probe. No gate, verdict or consent rule changed.

Rechecked 2026-11-15 (UTC) against the feature-range secret scan: after every
worker run, before the judgement turn, the engine now scans the feature's own
commit range (sequentially `feature_base_sha..HEAD`; in a parallel worktree
`start_sha..HEAD`) via `GitRepo::secret_scan_range`
([git_ops.rs](../../../crates/engine/src/git_ops.rs)), with the allowlist read
from the mission's approval-pinned `base_sha`. Gate commands, the merge
pre-gate and the `kranz exec --push` range scan are unchanged.

Rechecked 2026-11-15 (UTC) against the `docs/tickets.md` change adding a
section on reshaping a parked draft (abandon, then redraft). No gate changed.

Rechecked 2026-11-14 (UTC) against a second `docs/tickets.md` change for `kranz ticket import-atlas`: only the section on tickets imported from a Magic Atlas bundle changed (what the reference-only loose end shows when a reference link carries its facts and kinds). No gate, acceptance requirement or consent behavior changed.

Rechecked 2026-11-15 (UTC) against a test-only change in `control.rs` and `container_egress.rs`: two unit tests no longer depend on the scratch directory sitting outside a mission directory, so they pass under the contract gate's `TMPDIR`. No behaviour described here changed.

Rechecked 2026-11-14 (UTC) against the grant decision binding fixes: grant decisions from REST, the dashboard and Slack may name the pending request's sequence number and kind and are refused as superseded on a mismatch; an expired one-call permission card stays in place in the dashboard. Gate behaviour and the denial signal are unchanged.

Rechecked 2026-11-13 (UTC) against the `docs/tickets.md` change for `kranz ticket import-atlas`: only the section on tickets imported from a Magic Atlas bundle changed (reference links, fact ids, kinds in words and stored text in schema 3 loose ends). No gate changed.

Rechecked 2026-11-13 (UTC) against a test-only change in `agent_env.rs`, `command_exec.rs`, `comparison_metrics.rs`, `knowledge.rs` and `sandbox.rs`: five engine tests no longer depend on where the contract scratch directory lives. No product code changed. Gate commands, contracts and containment rules are unchanged.

Rechecked 2026-11-12 (UTC) against the Sgian mission-runner terminal wiring: `runner` binds each uncontained worker session's `run_id` across `run_session_to`, and Sgian `terminal/create` enforces worker and authority deny patterns before live operator consent. Gate commands, contracts and containment rules are unchanged.

Rechecked 2026-11-11 (UTC) against the CLI change (`kranz queue --timing`, a read-only report). No gate changed.

Rechecked 2026-11-11 (UTC) against the lock split: the merge takes its own lock (`acquire_repo_merge`), so merges serialize against each other and against a mission that works in the primary checkout, and no longer against a mission running in its own worktree. The merge steps and gate rules are unchanged.

Rechecked 2026-11-11 (UTC) against the second audit round: the worker-run judgement and final-gate judgement prompts carry worker reports, commit subjects and diff stats inside untrusted-text fences. Verdict rules are unchanged.

Rechecked 2026-11-11 (UTC) against the evidence fixes: each contract-command and failing pty result reaches the functional validator as an engine-written verdict line followed by the command's output inside an untrusted-output fence, and the final gate adds a critical finding for a pty-script assertion whose latest transcript verdict is not PASS. Gate commands and the unexecuted-assertion backstop are unchanged.

Rechecked 2026-11-11 (UTC) against the base-policy merge check: the gate suite and the secret allowlist are still read from the live base, and a merge now refuses with `base_policy_changed` when either differs from the approval-time base until the caller accepts the current policy by digest. Gate execution order and stop-at-first-failure are unchanged.

Rechecked 2026-11-11 (UTC) against the push-guard and secret-scan fixes: the diff scan now tracks hunks, so added lines that start with `++` are scanned and header-shaped content cannot switch on the generated-bundle exemption; a checkpoint diff that cannot be read refuses the commit; the bearer and basic rules honour the placeholder allowlist and skip plain prose. Gate commands and contracts are unchanged.

Rechecked 2026-11-11 (UTC) against the consent-binding fixes: a denial whose target would be enforced as a pattern (a path with glob syntax, a wildcard host) or that carries control or reordering characters is no longer offered as a grant and stays an ordinary finding or block. Gate commands, the grant cap and deny semantics are unchanged.

Rechecked 2026-11-11 (UTC) against the relicensing: `scripts/check-package-licenses.sh` now compares each package archive against the repository Apache 2.0 license instead of the MIT notice. The comparison, the package list and the gate that runs it are unchanged.

Rechecked 2026-11-11 (UTC) against the merge-binding fix: conditional merge gates and path-scoped standards now see changed paths exactly as stored (never C-quoted), and the merge refuses a mission branch that moved after validation. Gate commands and acceptance rules are unchanged.

Rechecked 2026-11-10 (UTC) against the plan-consent and branch-resolution fixes: the approval-time contract lint runs contained even at `sandbox.enforce: off` and is reported as skipped when nothing can contain it; merge and external gates resolve branches as `refs/heads/<name>`. Gate commands and acceptance rules are unchanged.

Rechecked 2026-11-10 (UTC): Added `sgian-grant-key` scrubbing (`sgk_<64-hex>`), `serve.grant.key` rotation in `kranz serve`, and opt-in `SgianTerminalProvider` for uncontained host ACP sessions; gate contracts, contained ACP proofs and acceptance requirements remain unchanged.

Rechecked 2026-11-09 (UTC): Merged the nine named terminal Docker proofs and ACP v2 admission checks onto v0.5.0 main alongside workspace gate sandboxing and GLib backport checks. Gate contracts and acceptance requirements remain unchanged.

Rechecked 2026-11-07 (UTC): Reconciled the nine named terminal Docker proofs with upstream security and pane regressions. R5 remains open; recoverable terminal-budget receipts do not by themselves establish an attempt-level resource failure or real-adapter qualification.

Rechecked 2026-11-07 against the security audit fixes: all six workspace command lanes use the existing gate sandbox, static dashboard paths use pinned no-follow directory handles, and ordinary serving authenticates reads. CI adds verified GLib source backports, optimized iterator and macro-diagnostic regressions, and a full Linux desktop check. Gate contracts and acceptance requirements remain unchanged.

Rechecked 2026-11-02 (UTC) against the signal intake pipeline: Ubuntu and macOS CI lanes run the non-vacuous `signal_injection_suite_test` gate proving nonced untrusted signal fences hold and `signal-proposal: unconsented` tickets refuse draft, approve, queue, and scheduling, while `commands.rs` adds `kranz signal` and `kranz draft --consent-signal`.

Rechecked 2026-10-22 (UTC) against P2/P3 engine hardening and contract read-back: `contract_controls::readback` adds isolated model read-back and operator comparison disposition (`contract-readback:<assertion>`), and `test_capability` adds `KEYCHAIN` pre-flight coverage on `macos-14`.

Rechecked 2026-10-18 (UTC) against the security and correctness hardening sweep: validator report parsing requires a schema-matching JSON object, bounded gate process-group cleanup holds the leader until group signaling, and merge twin cleanup refuses symlinks. Gate contracts are unchanged.

Rechecked 2026-10-12 (UTC): R4 adds three named Docker terminal proofs for expiry/retention and the child OOM hint, capacity before consent, and repeated polling plus independent pending controls. CI requires all nine terminal cases without skip markers. R5 still owns multi-minute builds and the remaining cancellation/exhaustion qualification.

Rechecked 2026-10-11 (UTC) against the hosted stack headroom change: stream read buffers moved to the heap and large stage futures are boxed where they are awaited. Memory placement only; no stage, gate, permission or invariant behavior changed.

Rechecked 2026-10-06 (UTC): R3 preparation adds required descriptor/file-size and kernel-accounting proofs to the Linux lane (eight resource-observation proofs total). Live qualification is ignored by default and requires an approved digest; synthetic and offline-workload passes cannot admit production v2.

Rechecked 2026-10-06 (UTC) against ACP resource failures (R2). The Linux ACP
lane gained six named resource proofs, including trusted failure attribution,
forged-record rejection, honest success under throttling, completion replay and
abort/owner-death cleanup. Missing observations remain explicit; an exit code
alone is not a resource receipt. Local Docker proofs use synthetic peers; native
Linux CI and later production qualification retain separate obligations.

Rechecked 2026-10-04 (UTC) against ACP profile resource ceilings (R1); the Linux ACP containment job now requires both resource-limit create metadata and a complete fixture mission with guest readback and profile/container receipts by name. Production v2 profiles remain unavailable pending qualification.

Rechecked 2026-10-04 (UTC): the container fixture helper now matches its
Unix-only test callers. Production containment, authority and deadlines are unchanged.

Rechecked 2026-10-03 (UTC) for the completed container-denial fixture scope.
File and network access probes require guest receipts and confirmed cleanup;
production routing, process ownership and mission contracts are unchanged.

Rechecked 2026-09-30 against the container-denial fixture changes: production
sandbox policy and deadlines are unchanged. File-access denial probes now
require guest execution, the expected access failure and confirmed cleanup;
local synthetic checks do not substitute for the live Linux receipt.

Rechecked 2026-09-29 (UTC) against the AGENTS.md and ticket publication guidance; gate commands, acceptance requirements and consent behavior are unchanged.

## Human review evidence

Rechecked 2026-09-22 for v0.4.0: Sgian's fixed client-credential shape is covered
by the shared scrubber, including bare output and structured evidence strings.
This remains defense in depth, not a complete secret-disclosure guarantee.

`kranz review-packet` and the dashboard share a read-only projection. Tests cover
dirty source edits, absent or changed artifacts, zero assertions, expiry,
legacy logs and exact pending decisions. The contained evaluator fixture cannot
read marked human audit files or reach the host listener. Human API reads require
header authority and cannot mutate the report, event log or control inbox.
Existing stage consumption remains authoritative. See [review packets](../../review-packets.md).

## Explicit external evaluator checks

The schema-5 evaluator runner is shared by explicit library calls and mission stages.
`load_for_config` admits tracked external evaluators on supported contained hosts.
The mission's external checks run contract commands under the resolved contract
shell and per-assertion time limit. After each command, the snapshot must still
match the candidate before the engine accepts the observation.
A tracked repo-relative `packDir`
is read via `pack::load_for_config_at_ref` at the mission's pinned `base_sha`
for run start, worker/validator prompt registration and the final gate's own
pack gates (feature f-2-1), so a mission-branch edit to the pack cannot
reshape what guides or judges that same mission; absolute and untracked
`packDir`s still load from disk, unaffected by any git history. See
[pack-contract.md](../../pack-contract.md). `rust-linux-external-evaluator`
runs `gate_subprocess_v1` with the Docker opt-in and a pinned synthetic Python
image. Missing Docker/image support fails that job; ordinary workspace tests
print `SKIP-EXTERNAL-EVALUATOR` when the explicit opt-in is absent. These tests
exercise protocol, byte pinning, artifact imports and containment without model
calls. That CI step runs unrelated fixtures sequentially so they do not compete
for bounded Docker inspection and cleanup. Creation consumes the evaluation's
remaining wall-time budget instead of a separate five-second cap; it is never
retried automatically. Delayed creation, deadline expiry and cancellation have
a real-Docker regression. This is not a throughput qualification. The job retains its synthetic proof logs on failure as well as
success. See [external evaluators](../../external-evaluators.md) for API boundaries,
retention and recovery limits.

The same Linux job also runs `acp_containment_v1` with
`KRANZ_ACP_CONTAINER_TESTS=1`. It requires the named descendant/lifetime and eight resource-observation daemon proofs and the seven ordinary-profile
mission/credential-echo proofs by name and rejects `SKIP-ACP-CONTAINMENT`; the owner helper and pure admission
tests do not substitute for those proofs. The same job explicitly runs the
synthetic cache-read/denied-write proof and rejects its skip marker. Optional
container tests use a bounded daemon probe; ACP/gate/mount proof flags still
fail closed when an installed CLI cannot reach a daemon. Synthetic control tests additionally
require confirmed absence after asynchronous deletion and failure when a
namespace persists. The MCP descendant proof exchanges initialization and a
tool call with a detached child, requires thirteen containment denials and a
real tool-written deliverable, and confirms that no ACP callback mediated it.
It then exercises the bounded ACP
compatibility probe with deterministic contained peers, without provider
credentials or model calls. The opt-in `shell-once` fixture additionally requires
one exact command, a synced one-time permission decision, delivery and completion
evidence, the expected file, an unchanged primary tree and a host-created feature
commit. Twenty-nine cases include targeted refusals and independent daemon-absence
checks, including Codex's exact observed permission wrapper and rejection of
added commands. Synthetic Claude peers also check fixed nonessential-traffic
suppression before initialization across key/OAuth/file-login channels. The
default report-only path still refuses tools. These checks cover the direct-backend Docker proof
path. Two explicit qualified profiles now admit ordinary worktree workers on
macOS/Linux ARM64 Docker. A test-only profile proves approval, one-call consent,
contained shell delivery, host checkpoint, fresh scripted review, external gates,
offline local merge and portable export; a separate credential-echo case checks
refusal and cleanup. The new Docker fixtures hold the shared environment-test
lock so another test's fake runtime cannot redirect them. The S7 fixture matrix
adds a seeded defect and repair with fresh consent/review, pause with a stale
click, post-approval policy drift, checker failure, exact-tree merge and export
after runtime cleanup. A paused sequential feature returns to the run loop before
checkpoint, judgment or retry. These scripted fixtures do not qualify live
governed missions. See
[ACP containment](../../acp-containment.md).

## The full-workspace gate suite

The shared ACP extraction adds an isolated packaged-crate check,
`scripts/check-acp-client.py`, so engine feature unification cannot hide runtime
or dependency coupling. Shared synthetic fixtures exercise both raw updates and
Kranz event normalization; they do not replace the existing contained worker
qualification or live-provider evidence.

The contained ACP completion regressions delay an earned nonzero Docker exit
past the native grace, require a missing status to fail at the contained
deadline, and prove that EOF shutdown stops a successful but lingering peer
and its detached descendants. CI requires both named proofs. The Windows
contract-lint timer fixture runs the test executable itself and requires its
post-sleep marker, avoiding both network-based delays and PowerShell startup.

Before declaring any Rust change done, run all four — bare, reading raw exit
codes ([AGENTS.md](../../../AGENTS.md) rules 1–3):

```bash
cargo fmt --all --check     # fix with: cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
```

`.github/workflows/ci.yml` runs fmt/clippy/workspace tests on Ubuntu and
Windows (no standalone `build` job — `cargo test` covers it), a separate macOS
workspace suite, and a wrapped macOS dogfood suite. The Ubuntu and macOS
workspace suites run with a temp directory of their own and fail when a
passing run leaves anything in it (`scripts/check-test-temp-leftovers.py`).
The Windows lane begins
with the explicit minimal host-preparation step — drive-root and derived
profile-parent metadata ACEs plus the per-boot null-device descriptor — then
runs the production LPAC/AppContainer containment receipts. It ends with a
stock-developer-box regression guard that re-runs the exposed targets from
`cmd.exe` with Git's `usr/bin` stripped from PATH, because the ordinary lane
runs under `pwsh` (which never sets the `=ExitCode` pseudo variable) and with
POSIX coreutils present, and so cannot observe either failure class. The
Ubuntu lane enables unprivileged user namespaces on its ephemeral runner and
executes the real bubblewrap hostile-boundary and warm-overhead receipt. The
MSRV lane runs
`cargo check --workspace --locked` on Rust 1.88. Jobs that pull container
images (the image build, container egress, the external evaluator and the
Ubuntu rust lane) first point the runner's Docker daemon at a registry mirror,
because GitHub-hosted runners share Docker Hub's anonymous pull budget; the
supply-chain lane installs cargo-deny from its checksummed release tarball for
the same reason. Dedicated jobs cover the
full-history knowledge refresh, supply chain/public-tree checks, Gas City pack,
dashboard, Tauri on macOS/Windows, and Docker. The dashboard lane runs
`npm ci`, high-severity audit, `npx tsc -b`, build, embedded-bundle freshness,
tests, and lint. The Even G2 lane runs install, high-severity audit, tests,
package construction (including type/build checks and license notices), and lint.
Physical glasses acceptance remains a separate operator receipt. Ubuntu and
macOS also build and exercise the bounded ACP compatibility probe with a local
synthetic peer; this check requires no provider credentials or model calls.

The supply-chain job also checks the five package Apache 2.0 license copies, regenerates
the locked Rust dependency notices with pinned cargo-about 0.9.2, and rejects
generic-license fallbacks without upstream source text. Archive tests verify
the binary and notice payload for all five release targets. The dashboard
build generates its bundled dependency notices; the embedded-bundle freshness
check covers that file too. `kranz licenses` exposes the project and dependency
notices from a copied executable outside a checkout.

Windows session and gate completion explicitly retire temporary AppContainer
ACL grants and profiles. Cleanup failure is a non-success result, with Drop as
a retry fallback. Overlapping leases retain shared boundary baselines until
their grants are removed and inheritance is restored.

Public releases require Gitleaks, the committed domain policy and the
owner-reviewed confidentiality vocabulary. The release workflow sets
`KRANZ_REQUIRE_OPERATOR_MARKERS=1` and rejects missing or empty input.
Tree checks scan tracked paths and content. History checks inspect all
reachable objects and reject shallow clones. The [reviewed history
digest](../../releasing.md#0-public-distribution-prerequisites) accepts
only the original exposure. A new commit containing the same file fails
even after a later deletion. Logs omit private terms and matched content.
Ordinary CI uses synthetic fixtures. An optional local scan without markers
reports a skip and cannot establish release readiness.

The `knowledge-refresh` job checks out full history, then runs
`cargo run --locked --package kranz -- knowledge-refresh`. Full history is
required: a shallow clone cannot prove whether a cited path changed after a
note's `last_verified` date. Any stale or unverifiable note fails the job.

**Why not `-p kranz-engine`?** A crate-scoped pass hides breakage in the
crate's consumers (cli, server, slack). `--workspace` is the only trustworthy
final regression check. Never pipe a gate (`... | tail -1` once masked a build
failure and shipped a broken push) — run it and read its exit code.

## Anti-vacuity test contract

A contract `command` assertion that names a test filter must guard against a
filter matching **zero** tests (which passes vacuously as `0 passed`). Write
it as ([AGENTS.md](../../../AGENTS.md) rule 5):

```bash
out=$(cargo test --workspace <filter> 2>&1); rc=$?; printf '%s\n' "$out"; [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -qE 'test result: ok\. [1-9]'
```

The `[1-9]` forces at least one passing test. Before shipping the filter, also
confirm it does not collide with a pre-existing test name.

**Why the visible form, not the old pipe.** The older
`cargo test --workspace <filter> 2>&1 | grep -qE 'test result: ok\. [1-9]'`
form prints nothing on its own stdout/stderr (the `grep -q` swallows
`cargo`'s output), and it ignores `cargo`'s own exit status: the pipeline's
exit code is `grep`'s, so an earlier test binary's `ok. 1 passed` can satisfy
the grep and mask a later binary's failure in the same `cargo test`
invocation. The m-7886d9 incident hit exactly this: a later crate's failure
was masked by an earlier crate's passing summary line. The visible form
above captures the combined output once, always prints it, and only greps
it after confirming `cargo` itself exited zero — so the gate's own evidence
is never swallowed and a later failure can't hide behind an earlier pass.
See also the [`swallowed-output` gate](#which-shell-runs-a-contract-command)
below, which flags assertions shaped like the old pipe, and
[Kept output of failed contract commands](#kept-output-of-failed-contract-commands)
for where a failing run's output ends up regardless.

## Which shell runs a contract command

A contract `command` assertion runs under one shell per platform and gate
posture. Repo-authored commands (merge gates, workspace bootstrap, readiness
and data hooks, external gates, pack and standards gates) are a separate lane
and keep the platform's default shell.

| Platform | Gate posture | Contract commands | Repo-authored commands |
| --- | --- | --- | --- |
| macOS, Linux | any | `sh -c` | `sh -c` |
| Windows | uncontained (`enforce: off`), Git's `sh` resolves | Git for Windows `usr\bin\sh.exe -c` | `cmd /S /C` |
| Windows | uncontained, no usable `sh` | `cmd /S /C` | `cmd /S /C` |
| Windows | AppContainer (`fs`, `fs+net`) | `cmd /S /C` | `cmd /S /C` |

The Windows `sh` is found from the engine's own Git installation
(`git --exec-path`, then `%ProgramFiles%\Git`). It is never looked up by bare
name on a child's `PATH` or working directory. The path is canonicalized and
refused if it lies inside the repository, the worktree, the mission directory,
the contract scratch, the temp directory or any sandbox write root
(`contract_shell.rs`).

The AppContainer contract path stays on `cmd.exe`. The CLI's AppContainer
normal-gate self test, which Windows CI runs, checks that path keeps inner
double quotes, then tries Git's `sh` inside the unchanged AppContainer wrap
and prints `KRANZ_WINDOWS_SH_CONTAINED=pass` or
`KRANZ_WINDOWS_SH_CONTAINED=fail: <reason>` on stderr. The check lives in the
self test because the AppContainer launcher is the `kranz` binary itself. The contained path can move to
`sh` only after that line reads `pass`, as a separate change.

`cmd.exe` receives the command as `/S /C "<command>"` with no escaping added,
so inner double quotes reach the program as written.

**Reading the `shell:` label.** The evidence names the shell that ran each
contract command:

- a validation-round line ends `(shell: <label>)`;
- a failing final-gate command finding starts `command failed (shell: <label>)`;
- the plan.md contract-lint section names the shell the approval lint used.

The label is `sh` on Unix, `sh (<absolute path>)` for a resolved Windows `sh`,
and `cmd` for `cmd.exe`. A failure labelled `cmd` on a command written in
POSIX syntax points at the contract, not at the work.

**The `host-shell-syntax` gate.** The named contract gates
(`contract_gates.rs`) are `vacuous-filter`, `wrong-polarity`,
`host-shell-syntax`, `passes-on-base` (approval only), `env-sensitive` and
`swallowed-output`. All are advisory: they record a verdict in the approval
decision, in plan.md and at the final gate, and never refuse approval or add
findings. A seventh, `uncovered-standard-gate`
(`contract_standard_gates.rs`), is approval only and only appears when the
operator has configured `standardGates`: advisory, like the rest, it
compares the contract's command assertions against that configured list and
records which configured gates the contract leaves uncovered. See
[docs/notes/contract-standard-gates.md](../../notes/contract-standard-gates.md)
for the matching rule and scope. `swallowed-output` flags an assertion shape that leaves no
evidence on failure — a command whose own stdout/stderr never reaches the
gate's own stdout or stderr, such as `NAME=$(cmd 2>&1) && printf '%s' "$NAME"
| grep -q …` (captured but never printed) or `cmd 2>&1 | grep -qE …` (piped
straight into a quiet grep with nothing captured anywhere). See
[Kept output of failed contract commands](#kept-output-of-failed-contract-commands)
below for why this matters: that artefact is the only evidence a reviewer
gets on a failing run, and these shapes throw even that away before it is
captured.
`host-shell-syntax` is judged against the shell the mission's validation and
final-gate commands will run under, which is not always the shell the approval
lint used. Under `sh` it always passes. Under `cmd` it fails and names the
assertion for each of these shapes:

- `$NAME` or `${NAME}` expansion outside single quotes;
- `$(...)` or backtick command substitution;
- a single-quoted argument;
- a leading `!` negation;
- `;` sequencing.

The anti-vacuity form above single-quotes its grep pattern, so it is flagged
on a Windows host that resolves to `cmd`. Install Git for Windows, or write
the check with double quotes only.

## Kept output of failed contract commands

When a contract `command` assertion does not pass — at a validation round
(due or not-yet-due) or at the final gate — the engine keeps a fuller tail of
that run's stdout and stderr. The runner scrubs bounded records before taking
either the 1500-character summary or the 64 KiB tail for each stream. It
discards overlong records while tracking redaction context across records.
The fuller tail goes to an uncommitted file at
`runs/contract-output/<milestone>-<stage>-<assertion>-<n>.log`
(`command_output.rs`) under the mission directory. The file's header records
the exit code or signal, whether the run timed out, the time limit, the
duration, bytes read and truncation per stream. The engine checks actual
byte counts before reporting that a command printed nothing. `<n>` starts
at 1 and increments so a re-run of the same assertion at the same stage
never overwrites an earlier round's evidence.

This is runtime state, not a repo artefact: `runs/` is gitignored and never
committed (see [Tracked vs runtime files](../operations/tracked-vs-runtime.md)).
Worker and validator sandboxes cannot read it — `runs/contract-output/**` is
read-denied in every sandbox profile and by an agent permission deny
(`sandbox.rs`, `permissions.rs`), and the directory is created before any
session spawns so the deny always has something to cover. Under
`enforce: off` with `dangerouslyAllowAll` nothing prevents the read — the
same limit that applies to every other authority file kranz denies by
default.

Findings keep the shorter scrubbed summary and reference the fuller
artefact by path. The fuller output stays on disk.

The engine-written finding gains a `commandOutcome` object (`types.rs`):
`exitCode`, `signal`, `timedOut`, `couldNotStart`, `limitSecs`,
`limitSource`, `artefactRef` (the `runs/contract-output/...` path above, when
one was written) and `printedNothing`. A validator cannot make its own
`commandOutcome` stick: the engine discards whatever a validator puts in its
own report JSON while parsing it (`runner.rs`
`parse_strict_validator_report_slice`). The engine then attaches the field
itself, and where depends on the stage. In a validation round
(`orchestrator.rs` `validation_round`), after the engine runs the due
contract's commands itself, it sets the failing due assertion's outcome on
every validator finding whose trimmed subject equals that assertion's id — a
finding naming a passing assertion, or a different one, keeps
`commandOutcome: None`. At the final gate (`orchestrator/finalization.rs`
`final_gate`), the engine's own command-assertion finding carries the
outcome directly; the missing-command case (an assertion with
`check: command` and no `command`) sets `couldNotStart: true` with no
artefact, since there was nothing to run. A not-yet-due assertion's failure
is the one case with no finding at all: its outcome is recorded on that
round's `contract.command.result` event only.

A final-gate command-assertion finding's evidence gains a line
`exit status: <code|signal N|none>; timed out: <yes|no>; full output tail
kept at <path>` (omitting the `full output tail` clause when no artefact was
written), plus a printed-nothing note when the command printed nothing on
either stream. The validator's rendered evidence line for a failing due
assertion gains `exit status: N; output kept at <path>`. A fix spec
synthesized from such a finding (`findings.rs` `synthesize_fix_specs`)
carries the same exit status, timeout flag and artefact path.

## Recorded contract command results

Every validation-round, not-yet-due and final-gate contract command the
engine runs also emits an audit-only `contract.command.result` event into
the mission's event log (`command_result.rs`). Its fields: `milestoneId`,
`assertionId`, `stage`, `passed`, `exitCode`, `signal`, `timedOut`,
`couldNotStart`, `startError`, `durationMs`, `stdoutTail`, `stderrTail`,
`stdoutTruncated`/`stderrTruncated`, `failureDigest`, and (on a non-pass, when
the engine wrote one) `artefactRef` — the `runs/contract-output/...` path of
the fuller kept-output artefact above. The event changes no verdict and
nothing the validator is shown.

`stage` is one of three wire values: `validation` (a due assertion run in a
milestone validation round), `validation-notdue` (an assertion scoped to a
later milestone, run as advisory in a validation round) or `final-gate` (the
final gate's run of every assertion regardless of due-at). The final-gate
result is recorded against the mission's last milestone.

The event uses the scrubbed summaries, bounded again to 4096 bytes per
stream. Truncation flags include loss during capture or summary creation
as well as the final byte limit. A timed-out run has empty tails.

Validation-round results exist only when the functional validator runs. The
approval lint and external-gate checks do not emit `contract.command.result`.
External checks record their own `orchestrator.decision` evidence.

`failureDigest` appears only on a non-pass. It is a sha256 over the outcome
label, exit code, signal, start error and the normalised tails, where
normalising means unifying line endings, stripping trailing whitespace per
line, dropping trailing empty lines and masking duration tokens (`0.53s`,
`120ms`, ...) as `<dur>`, so two runs of the same failing check that only
differ in how long they took still compare equal. Known limit: after a code
change, cargo's `Compiling ...` lines differ, so a real repeat failure may
not match — digest equality is evidence of the same failure, inequality is
not proof of a different one.

## Runtime-gated tests: skip loudly, fail where required

The rule above catches a filter matching zero tests. It does not catch the
neighbouring shape: a test that RUNS, returns early because a tool is missing,
and prints `ok`. libtest reports that identically to a test that did the work,
and the explanatory `eprintln!` is captured and never shown — a passing test's
output is swallowed, and a skipping test passes. So a capability can quietly
stop being exercised while CI keeps reporting success.

That is not hypothetical. `command_available` did not consult `PATHEXT`, so
`sandbox_container::detect()` never found `docker.exe` and the Windows
container tests skipped for the life of that lane. Fixing the lookup ran them
for the first time and they immediately failed on two real bugs.

Gate on [`test_capability`](../../../crates/engine/src/test_capability.rs)
rather than a bare `eprintln!` + `return`:

```rust
let Some(runtime) = detect() else {
    test_capability::skip(capability::CONTAINER, "no runtime on PATH");
    return;
};
```

Two mechanisms, because printing alone is not enough:

- **`KRANZ_REQUIRED_CAPABILITIES`** names what a platform must actually
  exercise. `skip` PANICS when a listed capability is missing, so a lane that
  starts skipping goes red instead of quietly green. CI declares expectations
  up front — ubuntu `git,bwrap,container,grep`; macOS `git,sandbox-exec`;
  Windows only `git`. The container sandbox provider is EVIDENCE-gated, not
  platform-gated: Linux rides its continuous CI receipt, Windows is refused
  outright (POSIX guest paths and `/dev/null` masks), and any other host is
  supported exactly when it passes a bind-mount round trip at run time. A
  runtime can accept a `-v` mount for a path its daemon cannot see and share
  nothing, so `container` stays out of the macOS required list: a Mac only
  qualifies when its runtime shares the paths a mission mounts.
- **`KRANZ_SKIP_LOG`** receives a ledger line per skip. A file survives
  libtest's capture where stdout does not, and each lane prints the ledger
  after the suite, so a green run still shows what it did not exercise.

Container gates create a labelled container and start it by verified full ID.
A guard supervises removal on exit, timeout or cancellation. Launch and
cleanup use the same allowlisted host runtime context. The worker's
sanitized environment crosses only through
explicit container flags, so a contract's `DOCKER_HOST` cannot redirect the
host runtime. Explicit empty proxy variables also prevent Docker's client
configuration from injecting proxy credentials into the payload.

## Empty-deliverable safety net

Selected command assertions can carry explicit valid/defective controls.
Approval and final validation run the same approved command in read-only,
contained disposable checkouts and record fresh advisory evidence. A positive
behavioral-check receipt is required: setup errors, zero tests and timeouts
remain inconclusive. Their execution directory is the read-only checkout;
writable sandbox roots remain private scratch. The control-specific runner
retains the leader PID until same-group descendants are killed on completion,
error, cancellation, or timeout. Ordinary gate execution is unchanged.
Controls never replace ordinary validation or the
empty-deliverable gate. Optional baseline/candidate pairs then run actual
revisions with the same checker and approved expectations. The retained pair
seals source identities, checker overlay and receipts; review/export verify its
digest. Current source and environment configuration can be compared without
creating scratch files or seeding caches. Mutable tools/services remain
unqualified, and pair diagnostics never replace required execution receipts. See [critical assertion controls](../../contract-controls.md).

`final_gate()` in [finalization.rs](../../../crates/engine/src/orchestrator/finalization.rs)
(feature f-2-2) captures the checkout once and counts
`commits_between(base, &reviewed_checkout.head)` filtered by
`!contract_sweep::is_meta_commit_with_paths` — a meta exemption requires both
an engine subject and permitted mission-artifact paths. A worker cannot hide
source changes merely by using a `[kranz]` subject (see
[contract_sweep.rs](../../../crates/engine/src/contract_sweep.rs)). If **zero**
non-meta feature commits landed, it emits `MissionFailed` ("Refusing to
COMPLETE on an empty deliverable diff") and returns `Failed`. If non-meta
commits exist but cancel out — a commit immediately reverted, or an
`--allow-empty` commit with an ordinary subject — a second check (feature
f-1-1) diffs the same two trees via `changed_paths(base, &reviewed_checkout.head)`,
excludes mission-record paths with the same `is_mission_record_path`, and
fails the mission the same way if what remains is also empty. Both checks run
FIRST, before any contract assertion — a green contract can never override an
empty deliverable ([AGENTS.md](../../../AGENTS.md) rule 8).

## Where command checks run

Each milestone validation round, final gate and external check stage
starts with a fresh detached checkout of the candidate commit and its
own scratch home. Contract commands, terminal sessions and pack gates
within a stage share that checkout. The engine discards it after use.
Worker build output, ignored data, untracked tools and files left by an
earlier stage are absent. If a check needs generated dependencies, have
the stage build them from committed inputs. Provisioning and readiness
still run in the worker workspace. The engine does not replay provisioning
hooks to populate a command checkout.

After each final command and pack gate the engine checks the disposable
tree and the reviewed checkout. A changed commit, tracked edits, new
nonignored files or hidden index flags invalidate the evidence even if a
later command could undo the change. The reviewed checkout must preserve
its HEAD attachment, mission branch, milestone tags, mission pool and
worktree refs, replacement refs, hooks, exclusions and execution-sensitive
Git settings. An unrelated branch, tag or identity setting can change
without invalidating final review. A validator session retains its broader
metadata checks.

At completion, the committed `plan.json` and `plan.md` must match the
SHA-256 digests recorded at approval or the latest approved revision.
Older approvals without digests support comparison of the structured
JSON plan only.

## Final-gate judgement (diff against the pinned base)

Once all milestones complete, `final_gate()` runs the mission's
`validation_contract`:

- **`command` assertions** are engine-run via `run_contract_command_timed` in
  the detached gate checkout with a sanitized environment that exports
  `KRANZ_BASE_SHA` set to the sha pinned at approval (never the live base
  branch). When enforcement is enabled, the resolved worker sandbox also wraps
  the gate. Qualified ACP profiles derive an offline gate policy with the same
  pinned image and no selected provider login; `off` keeps the environment-only
  posture. The wall-clock limit for each command assertion is resolved by
  [`contract_timeout::resolve`](../../../crates/engine/src/contract_timeout.rs):
  the assertion's own `timeoutSecs` wins, else the operator-only
  `contractCommandTimeoutSecs` in `~/.kranz/config.json`, else 600 seconds
  (`DEFAULT_CONTRACT_COMMAND_TIMEOUT_SECS`); every value is clamped to
  1..=14400 seconds (`MAX_CONTRACT_COMMAND_TIMEOUT_SECS`) so no plan or
  config can disable the limit. Validation rounds resolve and enforce the
  same per-assertion limit before the final gate ever runs. A timeout stays
  a critical, non-waivable `command-assertion` finding — it is never treated
  as a pass — but its evidence says the command timed out, states the
  resolved limit and which source it came from (`plan timeoutSecs`, `config
  contractCommandTimeoutSecs`, or `default`), and points at raising the
  limit. Validation-round evidence for a timed-out assertion shows a
  `TIMEOUT after <n>s (limit from <source>)` verdict instead of `PASS`/`FAIL`.
  A non-zero exit that is not a timeout produces an ordinary critical,
  non-waivable `command-assertion` finding.
- **`agent-judgement` assertions** get one orchestrator verdicts turn, shown
  the `diff_stat(base, "HEAD")` where `base` is the pinned `base_sha` (falls
  back to `base_branch` only for legacy missions with no pinned sha).
  Unparseable, missing, or duplicated verdicts fail conservatively. Decision
  turns parse with `runner::parse_decision`, which takes the whole trimmed
  reply or the content of exactly one fenced block. The old greedy
  first-`{`-to-last-`}` span is gone: it read a JSON object the model had quoted
  and explicitly disowned (the 2026-09-01 adversarial audit, H10).

Empty findings → `complete_mission()`, subject to the approved review-evidence
and checkout-integrity checks below. Otherwise findings route through
`convert_findings`: only waivable findings can be cleared by model judgement.
Command failures and enforced Flight Rules findings reject model waivers; an
enforced rule's separately authenticated human waiver must already match its
exact evidence, and a missing manual attestation parks for operator action.
A fix answer reopens the last milestone with fix features (until the fix-cycle cap, then
`MilestoneBlocked`). A third route exists only for `command-assertion`
findings: if the orchestrator judges a failing command assertion
author-broken (a false negative — the requirement is genuinely met, verified
by the milestones that already passed, but the assertion's own command is
wrong), it escalates straight to the operator via `MilestoneBlocked` with the
failing-command evidence attached, spending no fix cycle. The guard in
`convert_findings` honors this verdict only for findings whose
`class == "command-assertion"`; a mislabelled non-command finding falls
through to the normal fix/waive handling.

## Harness-fault blocks in milestone rounds

The third route above is not final-gate-only: a milestone validation round
tags every finding whose trimmed subject names a DUE command assertion with
`class = "command-assertion"` before emitting its `validation.finding`
events
([`tag_command_assertion_findings`](../../../crates/engine/src/contract_command_triggers.rs)
called from the milestone round in
[orchestrator.rs](../../../crates/engine/src/orchestrator.rs)). This happens
before `convert_findings` runs, so its `commandBroken` escalation — see
above — is honored in milestone rounds exactly as it is at the final gate,
and still only for findings whose class is `command-assertion`.

Two further triggers are deterministic and read from the round's recorded
`contract.command.result` events, never from validator prose
([`immediate_trigger`, `same_failure_after_fix`](../../../crates/engine/src/contract_command_triggers.rs)):

- the command could not start, or the shell rejected it before the program
  ran (a `sh`/`bash`/`dash` syntax error at exit code 2, or a `cmd.exe`
  `was unexpected at this time.` parse error). Command-not-found (exit 127
  or 9009) is deliberately excluded: the missing program may be the
  mission's own unbuilt deliverable, which a worker can still fix;
- the same assertion fails with an equal `failure_digest` as the previous
  round on this milestone, after a fix feature was created from a finding
  naming that assertion — i.e. a fix cycle meant to address the failure ran
  and it came back unchanged.

When either trigger fires on a DUE, failing command assertion, the
milestone round blocks the whole round with `BlockCause::ContractBug`
before any conversion turn runs: no fix feature is created and no fix cycle
is spent, even if the round also holds ordinary product findings. The
`MilestoneBlocked` reason
([`harness_fault_block_reason`](../../../crates/engine/src/contract_command_triggers.rs))
names every triggering assertion, its trigger, its exit code or start
error, and an output tail, and states the operator's options: correct the
contract, or abandon.

Product findings and fix-cycle accounting are unchanged by any of this: a
finding about product behaviour still becomes a fix feature exactly as
before, and the fix-cycle cap still bounds fix rounds the same way.

Correcting the contract has a real limitation today: `ensure_contract_extends`
in [reducer.rs](../../../crates/engine/src/reducer.rs) refuses any
`plan.revised` that changes an approved assertion's `command`, so an
operator who wants to fix the assertion itself must abandon and re-plan
with a corrected contract rather than revise in place. See the
`contract-assertion-repair` ticket for the follow-up this implies.

## Milestone-scoped assertions

A contract `command` or `pty_script` assertion may carry `milestone`, naming
a plan milestone title ([`contract_scope.rs`](../../../crates/engine/src/contract_scope.rs),
matched via `norm_title` after trimming and ignoring case). `approve_plan`
refuses a plan whose contract names an unknown or ambiguous milestone title,
naming the offending assertion's id in the error; the same check runs on
every plan revision, and a revision may not change an assertion's
`milestone` field once approved. An unscoped assertion (`milestone: None`)
behaves exactly as before this feature.

At validation round `round_index` (0-based, aligned to milestone position),
an assertion is **due** when it is unscoped, or when its named milestone is
at or before that round; otherwise it is **not yet due**. A not-yet-due
assertion still runs every round — engine-side, exactly like a due one — but
its result is recorded as a `validation.assertion.notdue` event instead of
feeding the validators' evidence or `contract_results`, so a failure there
cannot become a blocking finding before the assertion's own milestone. A
validator finding whose `subject` names a not-yet-due assertion is diverted
to a `validation.finding.notdue` event instead of `validation.finding`: it
never reaches `convert_findings`, so it raises no fix feature, no fix-cycle
bump and no milestone block. Both events are additive and record-only;
pre-field logs simply never scoped a contract to milestones.

Final-gate judgement (below) is unaffected by due-at scoping: it runs every
`command` and `agent-judgement` assertion in the approved
`validation_contract`, due or not, exactly as it always has.

## What a validator is allowed to run

A validator session's `Bash(<command>*)` allow list comes from the approved
contract's `command` strings plus config `allowValidatorCommands` and operator
grants, folded in by `permissions::for_role`. The commands a worker REPORTS it
ran are not in it: that field is model-authored JSON with no human step between
the report and the rule, so feeding it in let a worker mint an allow rule for
the read-only role. Those commands still reach the validator prompt, labelled
as the untrusted claim they are (the 2026-09-01 adversarial audit).

## Merge pre-gate

`merge_mission` in [merge.rs](../../../crates/engine/src/merge.rs) sequences,
in order, refusing early and leaving base untouched on any failure:

1. `is_clean_tracked_strict()` refuses a dirty tracked tree
   (`RefusedDirtyTree`) before any gate runs.
2. Pin the live base and mission tip SHAs. If a validated tip was supplied,
   the mission tip must match it. Changes to the base's gate suite
   or secret allowlist since approval require acceptance of the current
   policy digest. Scan every commit in `base_sha..mission_tip_sha` using
   the allowlist from the pinned live base. An unwaived finding returns
   `SecretScanFailed`.
3. Parse the tracked `.kranz/merge-gates.json` from the pinned live base. A
   missing, invalid, empty, or conditional-only suite fails closed before any
   command; the mission branch cannot weaken the policy judging itself.
4. Merge the pinned mission SHA into the pinned live base in a detached scratch
   worktree. A conflict is aborted and the primary checkout remains untouched.
   Cleanup removes only the scratch worktree created by this merge. Inspect
   any leftovers manually before removal.
5. `run_gate_suite` ([merge_gate.rs](../../../crates/engine/src/merge_gate.rs))
   runs applicable repo-defined commands against that exact integration commit
   in order, with a 600-second process-tree timeout and sanitized environment.
   `cwd` must be repo-relative without parent components;
   optional `whenPaths` prefixes select component-specific gates. Stops at the
   first failure → `GateFailed`.
6. Recheck that the live base SHA has not moved, then fast-forward it to the
   exact tested merge commit. The repository's merge lock serializes this
   transaction against sibling Merge requests, and against a running mission
   only when that mission works in the primary checkout.

Kranz's tracked suite mirrors its CI: fmt/clippy/workspace tests always, plus
the six dashboard gates when `apps/dashboard` changed. Other repositories
define their own language/toolchain commands; see
[docs/merge-gates.md](../../merge-gates.md).

The merge path **never pushes** ([AGENTS.md](../../../AGENTS.md) rule 4).
A non-blocking `StaleBaseWarning` fires when the pinned base
trails ≥1 merge commit already on the live base.

## Reviewer independence

Optional approval-pinned `reviewerIndependence` requirements are checked against
recorded worker backend/model identities after reviewer resolution and before
every primary, retry and confirmation launch. Unknown identity, same-family
fallback or skipping a required reviewer blocks with an event-log explanation;
config changes and replay cannot erase the approval pin. Before milestone
closure (including a skip), final gates, and mission completion, each required
role must also have a successful compatible run in the latest relevant
validation round. Later work, changed review context, or tamper invalidates that
evidence. A pending-only plan revision preserves unaffected completed-prefix
reviews. All missions must preserve the clean checkout through final gates
and lesson preparation. The engine checks after each final contract command
and blocks on drift. With reviewer independence enabled, drift starts a fresh
validation epoch and requires review again. Existing validator containment remains
mandatory. See [config composition](../../config-composition.md#reviewer-independence-reviewerindependence)
and [the gate](../../../crates/engine/src/reviewer_independence.rs).

## Secret scanning — four layers

All backed by [scrub.rs](../../../crates/engine/src/scrub.rs) (curated
`OnceLock` regexes for PEM/vendor tokens/headers/connection-strings + one
entropy-gated pass ≥4.0 bits/char; no external deps).

- **Redact-at-write ingest gate:** `EventLog::append_redacting`
  ([event_log.rs](../../../crates/engine/src/event_log.rs)) runs
  `scrub_json_value` over every string leaf before the line reaches
  `events.jsonl`; the `append_with_redaction_audits` wrapper then emits
  `secret.redacted` audit events carrying only `rule_id` + `fingerprint` +
  `location` (never the raw value). The line's integrity fields are computed
  after the scrub, so the chain covers the redacted bytes that land on disk and
  a redaction is never mistaken for tampering. Worker messages also pass
  through `scrub_and_truncate`
  ([runner.rs](../../../crates/engine/src/runner.rs)).
- **Feature-range scan:** before judgement the engine checks the feature
  ([git_ops.rs](../../../crates/engine/src/git_ops.rs)), with the allowlist read
  from the mission's approval-pinned `base_sha` (so an allowlist edit inside
  the mission waives nothing):
  - **Sequential:** `secret_scan_range` checks commit messages and added lines
    throughout `feature_base_sha..HEAD`. The feature base stays fixed across
    respawns. If the net diff still contains a finding, the worker can receive
    bounded cleanup guidance with the fingerprint, rule and location, without
    a judgement turn. A later deletion leaves the original commit in history.
    History-only findings, unreadable history and exhausted retries fail the
    feature and block the milestone with cause `secret-scan`.
  - **Parallel:** `secret_scan_range` checks the history of `start_sha..HEAD`
    in the worktree. A finding fails the feature and its branch is never
    merged. There is no respawn in this path.
  - **Dispatch pool:** findings are noted on the candidate's line, record-only;
    the pool still parks for human judgement regardless.
  - An unreadable range is never a silent pass: on the sequential and
    parallel paths it fails the feature; for a dispatch-pool candidate it is
    noted on the candidate's line (record-only).
- **Merge and publication:** step 2 above and the explicit `exec --push`
  handoff scan commit messages and added lines throughout the range.
  These checks run independently of feature completion. History scans refuse
  shallow repositories.
- **`kranz scan`** ([commands.rs](../../../crates/cli/src/commands.rs) `cmd_scan`):
  `kranz scan --range main..HEAD` scans the commit history. The staged
  and default `HEAD` modes scan diffs. The command prints
  findings and exits `2`, else "secret scan passed" exit `0`. CI runs it in a
  dedicated `pull_request_target` workflow as the `secret-scan` job; repository
  contents stay read-only (the token can only report commit statuses), the
  workflow, scanner binary, rules, and allowlist all come from the trusted base
  commit, and proposed commits are fetched only as inert Git data.

Allowlist lives at `.kranz/secret-allowlist` (one fingerprint per line, `#`
comments); add a line only for a reviewed false positive.

## ACP permission checks

S4 adds live one-call consent through the existing writer and control inbox,
without widening command grants. CLI, mutation-authenticated REST, dashboard
and optional Slack submit the exact request/binding digest. Tests use local
peers and disposable authority data; they do not need provider login or Keychain
access. Fragmented stdout survives cancelled reads, and an answer waits until
an already-started protocol frame is complete. Future messages from a cooperative
peer cannot be predicted; this protocol check is not containment. A two-request
broker regression closes an expired request while its sibling can still receive
consent. Control regressions retain batch cancellation for all controls except
exact permission answers and noninterrupting messages. The separate real egress
proof records the default-bridge relay trust assumption and external-DNS denial
on the tested internal-only network; older or unrecognized daemon versions fail
the conservative admission floor.
See [live consent](../../acp-live-permissions.md).

The S5 stage drivers record evaluation, engine resolution and attempted
consumption separately for initial approval, proposed revisions, milestone
acceptance, final deliverables and local scratch-integration merge. Authority
comes from the original sealed approval record; changing live `packDir` cannot
remove checks. Source snapshots and current base/candidate refs are checked
again before consumption. Recovery closes unfinished attempts without replaying
checks or effects. CLI status, the dashboard and optional Slack expose blocked
or escalated checks; a retry collects fresh evidence and never overrides a
nonwaivable failure. External command-permission executables and Windows mission
evaluators remain refused; S4's separate live permission consent path is unchanged.
[Stage integration review](../../reviews/2026-09-18-gate-stage-integration.md).

The 2026-09-26 remediation makes external acceptance refuse hidden index flags,
uncommitted tracked changes, untracked source and changed private/excluded source
outside the exact mission-record metadata class. Unicode and ordinary framework
path labels retain control/traversal checks. Permission previews escape controls
and the engine refuses ambiguous allow decisions, including old pending records.
The controlled worker relay persists progress without waiting for a permission
request. See [review dispositions](../../reviews/2026-09-26-acp-gate-remediation.md).
