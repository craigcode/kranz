---
title: Mission pipeline & event-sourced core
owner: agent
freshness: check-on-touch
last_verified: 2027-01-01
verified_against:
  - crates/engine/src/evidence_bundle/statement.rs
  - crates/engine/src/evidence_bundle.rs
  - crates/engine/src/approval.rs
  - crates/engine/src/git_ops.rs
  - crates/engine/src/contract_standard_gates.rs
  - crates/engine/src/command_output.rs
  - crates/engine/src/contract_timeout.rs
  - crates/engine/src/contract_lint.rs
  - crates/engine/src/contract_scope.rs
  - crates/acp/src/lib.rs
  - docs/scoping/shared-acp-client.md
  - crates/engine/src/container_egress.rs
  - crates/engine/src/orchestrator/live_permissions.rs
  - crates/engine/src/review_packet.rs
  - crates/engine/src/acp_worker.rs
  - crates/engine/src/acp_resources.rs
  - crates/engine/src/backend_acp.rs
  - crates/engine/src/acp_terminal.rs
  - crates/engine/src/backend_acp/terminals.rs
  - crates/engine/src/orchestrator/external_gates.rs
  - crates/engine/src/gate_evaluation/driver.rs
  - crates/engine/src/gate_evaluation/lifecycle.rs
  - crates/engine/src/reviewer_independence.rs
  - crates/engine/src/reducer.rs
  - crates/engine/src/events.rs
  - crates/engine/src/types.rs
  - crates/engine/src/cost.rs
  - crates/engine/src/outcomes.rs
  - crates/engine/src/workspace_gate.rs
  - crates/engine/src/event_log.rs
  - crates/engine/src/control.rs
  - crates/engine/src/orchestrator.rs
  - crates/engine/src/orchestrator/finalization.rs
  - crates/engine/src/digest.rs
  - crates/engine/src/findings.rs
  - crates/engine/src/queue.rs
  - crates/engine/src/draft.rs
  - crates/engine/src/ticket.rs
  - crates/engine/src/signals/ledger.rs
  - crates/server/src/rest.rs
  - crates/server/src/ws.rs
  - crates/cli/src/exec.rs
  - crates/cli/src/main.rs
  - crates/engine/src/backend_claude.rs
  - crates/engine/src/merge.rs
  - crates/engine/src/paths.rs
  - crates/engine/tests/reducer_test.rs
  - docs/design.md
  - crates/engine/src/orchestrator/finalization.rs
  - crates/engine/src/contract_sweep.rs
  - crates/engine/src/disk_footprint.rs
  - crates/engine/src/escalation_metrics.rs
  - crates/engine/src/build_output.rs
  - crates/engine/src/config.rs
---

Rechecked 2027-01-01 (UTC) against the audit's Low fixes. Each Statement merge gate row now carries `closed`, and engine unit tests validate exported Statements against the schema. A seal floor file reading `0` seals from the first seq. Outcomes keep one approval source per mission in an `Option`. The pipeline described here is unchanged.

Rechecked 2026-12-31 (UTC) against the audit's Medium fixes. Replay refuses a plan approval whose source does not match its actor. The provenance chain, outcomes, review packet and Statement count only the first `plan.approved`, which is the one `apply` honours. The chain folds the log whenever a gate or permission resolution is present, so an orphan fails the export. A local model request now runs inside its session, so a pause can drop it, and a local worker is issued no Sgian token. The pipeline stages are unchanged.

Rechecked 2026-12-31 (UTC) against the pre-release audit fixes. `parse_log_bytes` refuses a sealed `v:2` line that differs from its canonical form. The validated tip, waiver counts and contract-lint counts are read from engine-written decisions only, and consultation summaries carry a `consultation: ` prefix. Merge and `exec --push` fail on a malformed latest tip record. A partial waiver granted alongside fix features is recorded. The Statement lists a standards waiver or attestation only while it binds the approved pin. Routing admits the local worker through `localRouteAdmitted`, and resume validates any local role against the current allowed hosts. The pipeline stages are unchanged.

Rechecked 2026-12-29 (UTC) for 0.8.0. The caller that commits the plan
records its approval route and actor. Revisions leave that original
attribution intact. [Evidence bundle format 2](../../attestation.md)
writes an unsigned Statement alongside the manifest when the mission head
and tree resolve. A missing pinned object cannot fall back to a moving
branch. Inspect the raw log for sensitive content before sharing a bundle.

Rechecked 2026-12-29 (UTC) against `crates/engine/src/types.rs`,
`crates/engine/src/config.rs` and `crates/engine/src/orchestrator.rs`. A role
gains an optional `localModel`, sent in place of `model` only while the role
runs on the local backend. `worker.spawned` still records the model the
session was sent. The pipeline stages are unchanged.

Rechecked 2026-12-28 (UTC) for 0.7.1. The queue checks the filename and mission ID against a bounded record under a retained directory. Signal appends check the size of the sealed record before writing. The pipeline stages are unchanged.

Rechecked 2026-12-27 (UTC) against the Beta 7 security audit remediation: `git_ops` enforces single-URL remote pinning and blocks `http.sslVerify`/`cookieFile`/`saveCookies`/`schannelCheckRevoke`, `EventLog` strictly fences buffered flushes and `Drop` on `(pid, generation, token)` and pre-creates `runs/pty-transcripts`, `SignalLedger` unconditionally sets the seal floor and enforces monotonic MACs, `standards_coverage` resets evidence across re-approvals and scopes waivers before later gate failures, `paths::open_read_nofollow`/`open_parent_nofollow` fail closed on unsafe `.kranz/` paths, `orchestrator` removes symlink-following `create_dir_all` ahead of `write_mission_record`, and all REST mutation POST routes use `parse_json_object`. The statements in this note still hold.

Rechecked 2026-12-26 (UTC) against the security audit fixes in this release: macOS gates lose Keychain, Mach registration, IOKit and default pseudo-terminal access (`gatePty` or a `pty-script` contract grants it), every profile denies the clipboard, `runs/pty-transcripts` is session-denied, planning prompts fence repository knowledge and lessons, `workspace.provider` is operator-only, the Slack bridge no longer falls back to a sole healthy repository, and event log appends check the lock holder's token. The statements in this note still hold.

Rechecked 2026-12-26 (UTC) against `crates/engine/src/orchestrator.rs`,
`paths.rs` and `review_packet.rs`. Mission records in a checkout
(`plan.json`, `plan.md`, `report.md`, the missions index and their
siblings) are written and read without following links. Approval runs
negative controls without `contractEnvPassthrough` values. The pipeline
stages are unchanged.

Rechecked 2026-12-24 (UTC) against `crates/engine/src/outcomes.rs` and
`crates/engine/src/escalation_metrics.rs`. Ratio fields changed from a
closure to an eager value for a compiler lint. The pipeline is unchanged.

Rechecked 2026-12-14 (UTC) against the orchestration and validation changes.
Command checks use a clean candidate checkout and private home per stage.
The approved and revised plan records carry digest checks. Final review
tracks mission refs and execution-sensitive Git configuration while allowing
unrelated work. Only lessons with local authenticated completion evidence
can enter later planning prompts.

Rechecked 2026-12-13 (UTC). The host reuses the ticket consent check
inside its bounded blocking worker. Standards waiver approval validates the
mission path inside the write worker. Consent, approval and waiver checks
still precede the corresponding actions. Cleanup rechecks eligibility
under the writer lock and verifies directory identity and lock ownership
before and after renaming the directory for removal.

Rechecked 2026-12-12 (UTC). Signal drafts record the required signal
and ticket in the mission history before plan approval. Hosted starts and
the engine check the verified receipt, including on resume. Approval and
re-drafting use the same ticket lock. A standards waiver is specific to
the finding and scoped diff that the operator reviewed.

Rechecked 2026-12-12 (UTC) against ticket reservation and signal consent,
the locked resume path, final checkout verification and publication. The
pipeline below follows the validated commit from the gate to the handoff.

Rechecked 2026-12-10 (UTC) against the tree-size walk change in
`disk_footprint.rs`: pending child directories are now held as names
rather than open handles, bounding open directory handles by tree depth
rather than width, and the walk now reports `complete: false` when any
directory it found could not be opened or listed, or an existing root
could not be opened, in addition to hitting the deadline or entry cap. A
missing root is still `{bytes: 0, complete: true}`. Nothing this note
states about milestone-boundary ordering or the reclaim step's call sites
changed.

Rechecked 2026-12-10 (UTC) against the build-output-dirs hardening in
`build_output.rs`, `config.rs` and `git_ops.rs`: `remove_build_output` now
also refuses an entry whose on-disk spelling differs from the entry, and
`ls_files_tracked_count` wraps the path in a `:(literal,icase)` pathspec so
the tracked-file check it drives covers exactly the one path, literally
and case-insensitively. Nothing this note states about the milestone-
boundary ordering or the reclaim step's call sites changed.

Rechecked 2026-12-08 (UTC) against the build-output reclaim step
(`orchestrator.rs`'s `reclaim_build_output` and
`active_tree_is_own_integration_worktree`, which wire the pre-existing
`build_output.rs` into the two milestone boundaries): at
milestone start (`begin_milestone`) and at the top of each validation round
(`validation_round`), BEFORE `record_disk_footprint` runs, the engine calls
`reclaim_build_output`. It is a no-op unless the operator-configured
`buildOutputDirs` is non-empty and the active tree is this mission's own
integration worktree (never the primary checkout, determined by
`active_tree_is_own_integration_worktree`, which compares canonicalised
paths and fails closed) — and even then only runs the
removal once a free-space probe on that worktree's volume reports a value
below `diskFloorBytes + buildOutputMarginBytes` (a probe failure, e.g. on a
non-Unix host, also skips the removal). When it runs, each configured
build output directory is removed via `build_output::remove_build_output`, which never
follows a symlinked entry or parent and skips a directory holding
git-tracked files, and exactly one `orchestrator.decision` is recorded,
naming every directory's outcome and bytes plus the measured free space
before and after, even when every entry was skipped or absent. This ordering
means `record_disk_footprint`'s subsequent floor check always sees
post-reclaim free space. See `validation/gates.md` and
`decisions/inviolable-invariants.md`.

Rechecked 2026-12-07 (UTC) against the disk-floor resume change
(`orchestrator.rs`'s `handle_blocked`, `disk_footprint.rs`,
`escalation_metrics.rs`): on each run, a milestone whose latest block carries
the typed cause engine/disk is re-measured before the loop consults the
operator; when free space on the worktree volume is back at or above the live
`diskFloorBytes` floor (or the floor is 0), the engine records an
`orchestrator.decision` naming the figures, emits `milestone.unblocked` with
block context engine/disk, and continues without a fix cycle or worker
respawn — otherwise it records the figures and stays blocked. Every other
block is unchanged. The run-loop paragraph above now describes this
exception; see `validation/gates.md` and `decisions/inviolable-invariants.md`.

Rechecked 2026-12-07 (UTC) against the `standardGates` config key
(`types.rs`'s `MissionConfig::standard_gates`, additive) and the new
approval-time `uncovered-standard-gate` report
(`contract_standard_gates.rs`, new) wired into `orchestrator.rs`'s
`approve_plan` alongside the other named contract gates: additive only,
nothing this note states about the plan-approval pipeline changed. See
`validation/gates.md` and `docs/notes/contract-standard-gates.md`.

Rechecked 2026-12-06 (UTC) against the empty-deliverable tightening (feature f-1-1): `final_gate` now also fails a mission whose net diff `base_sha..HEAD`, excluding mission-record paths (`contract_sweep::is_mission_record_path`), is empty even though non-meta commits exist — a commit plus its revert, or an `--allow-empty` commit. See `validation/gates.md` and `decisions/inviolable-invariants.md`. Nothing else this note states changed.

Rechecked 2026-12-06 (UTC) against the milestone-round harness-fault rule: `orchestrator.rs` now blocks a validation round when a due contract command could not start, was rejected by the shell, or fails with the same digest after a fix cycle, and `findings.rs` documents that `command-assertion` findings also come from milestone rounds. `validation/gates.md` describes the rule. Nothing this note states changed.

Rechecked 2026-12-05 (UTC) against the mission disk footprint change: `types.rs` gained the operator-only `diskFloorBytes` setting and the `disk` block cause, and `config::load` applies the 5 GiB default. Nothing this note states changed.

Rechecked 2026-12-04 (UTC): the commit landing this note's changes recorded
at 2026-12-04 UTC (past midnight); nothing further changed.

Rechecked 2026-12-03 (UTC) against the kept-output artefact for failed
contract commands (new `command_output.rs`, `command_exec.rs`, `types.rs`,
`event_log.rs`, `orchestrator.rs`, `orchestrator/finalization.rs`,
`findings.rs`, `events.rs`, `tests/reducer_test.rs`): on a non-pass contract
`command` assertion, the engine writes a scrubbed, size-bounded stdout/stderr
tail to an uncommitted `runs/contract-output/` file and records its path on
the engine-written `Finding.commandOutcome` and on `contract.command.result`'s
`artefactRef`; `event_log.rs` now also creates the `runs/contract-output/`
directory alongside `runs/` itself. The pipeline stages, their order and the
event-sourced core described here are unchanged — this is new evidence
attached to the existing finding/event shapes, not a new stage.

Rechecked 2026-11-27 (UTC) against the worker deny-grant change in `orchestrator.rs`: a worker is offered a grant to lift a deny rule only for the command whose denial stopped its session (`RunOutcome.stopping_denied_command`), and otherwise the engine records one decision and the run goes to the normal judgement and respawn budget. Nothing this note states changed.

Rechecked 2026-11-25 (UTC) against the milestone tag change (`milestone_tag.rs`, `git_ops.rs`, `orchestrator.rs`, `events.rs`): a milestone completed again after a reopen moves its local `kranz/<mission>/<milestone>` tag to the commit that passed, and `milestone.completed` gained optional `tagCommit`, `retaggedFrom` and `staleTag` fields. The pipeline stages and the event-sourced core described here are unchanged.

Rechecked 2026-11-24 (UTC) against a test-only change in `contract_lint.rs`: the lint timeout summary test gives its second run its own scratch directory, so the copied Windows sleep fixture is not overwritten while still open. No pipeline behaviour changed.

Rechecked 2026-11-23 (UTC) against the configurable contract-command timeout
(`contract_timeout.rs`, `contract_lint.rs`, `reducer.rs`, `planning.rs`,
`orchestrator.rs`, `orchestrator/finalization.rs`, `types.rs`): a contract
`command` assertion may carry `timeoutSecs` (1-14400), validated at plan
approval and every revision alongside the existing contract-controls check,
and a revision may not change an assertion's `timeoutSecs` once approved —
the same extends-only rule as its other fields. `PlanApproved`/`PlanRevised`
folding and `dry_run_revised_plan` gained this one extra validation call
each; no event, stage or pipeline order changed.

Rechecked 2026-11-23 (UTC) against the fix-id change: `findings.rs` picks a fix feature's id cycle as the next free one on the milestone (`next_fix_cycle`), so a repair or a tier escalation no longer reuses an id; `orchestrator.rs` gained comments and tests only. Pipeline stages, fix-cycle spending and event schemas are unchanged.

Rechecked 2026-11-22 (UTC) against `contract_scope.rs`: the `#[allow(dead_code)]` lines on `due_index` and `is_due` are removed, since the validation round calls both. Pipeline stages and event schemas are unchanged.

Rechecked 2026-11-21 (UTC) against the worker `git stash` deny: `docs/design.md` lists `Bash(git stash*)` in the worker deny set and says how each backend matches a deny rule on a compound command line; `backend_acp.rs` and `backend_acp/terminals.rs` gained tests only. Pipeline stages and event schemas are unchanged.

Rechecked 2026-11-19 (UTC) against `contract_scope.rs`: `validation_round` now
notes that a contract assertion may be scoped to a plan milestone, and that a
not-yet-due assertion still runs each round but is recorded record-only
rather than blocking. Pipeline stages, their order and the event schema are
otherwise unchanged.

Rechecked 2026-11-17 (UTC) against the foreground command limit in `runner.rs` and `types.rs`: worker and validator session specs now carry `BASH_DEFAULT_TIMEOUT_MS` and `BASH_MAX_TIMEOUT_MS`, set from config `agentCommandTimeoutSecs` (absent means 1800 seconds, `0` sets neither), so the Claude CLI keeps a long command in the foreground instead of moving it to the background after two minutes. Pipeline stages, their order and the event schema are unchanged.

Rechecked 2026-11-25 (UTC) against the validator grant-parking rule:
`RunOutcome` (`runner.rs`) now records `tool_calls_after_last_denial`,
`stopping_denied_command` and `last_tool_call`, and `maybe_park_for_grant`
(`orchestrator.rs`) offers a validator a grant only for the denial that
stopped its session; otherwise it records an `orchestrator.decision`
naming how the session ended, falls back to the existing single validator
retry, and blocks the milestone with cause `untrusted-validator` and the
same ending-state reason if the retry is still untrusted
(`docs/scoping/validator-park-only-when-denial-stopped-it.md`). Pipeline
stages, their order and the event schema are unchanged.

Rechecked 2026-11-17 (UTC) against the grant wait and stall record: the wait before a parked grant request is denied by default comes from config `grantRequestTimeoutSecs` (absent keeps one hour; `kranz exec` substitutes 300 seconds unless `--grant-wait` or the config key says otherwise), the engine prints one stderr line per request naming the wait and the answering command, and the denial reason states the wait. A worker run that ends without passing after the agent CLI moved one of its commands to the background is recorded as an `orchestrator.decision`, and the first such run per feature is not counted against `maxRespawns` (`docs/scoping/worker-long-command-stall.md`). Pipeline stages, their order and the event schema are unchanged.

Rechecked 2026-11-17 (UTC) against the temp-directory cleanup: on Unix `runner::run_session_to` owns the session's scratch home through `session_scratch::SessionScratch` and removes it after the hook records are folded, on every return path, and the worker spec builder owns it from before it is seeded, so a worker refused before its session starts leaves none; the decompose planner, the read-back reviewer, `ask` and the worker-auth preflight do the same, and the preflight probe now runs in a directory inside its own home, whose name ends in a UUID. The removal runs on the runtime's blocking pool. Nothing is removed on Windows. The `kranz` binary releases its empty git config directory after the runtime is dropped (`main.rs`, `git_ops::release_empty_global_config`). Abandon, `kranz clean` and the server's delete route remove a mission's worktrees that hold only committed files; see "Resumability" below. `EventLog::replaced_an_existing_lock` reports whether an acquire took an existing lock file over. Pipeline stages, event kinds and their order are unchanged. The long-lived orchestrator session's scratch home is still not removed.

Rechecked 2026-11-16 (UTC) against the Windows first-run fixes: the event-log lock now probes its holder on Windows (`OpenProcess`, with the process creation time as the identity token) and serializes a steal under a named mutex, so a dead holder is taken over there as on Unix. `kranz exec` checks the AppContainer host preparation before it creates a mission and prints its stdout line with status `ERROR` when the run errors. The review packet JSON gains `schemaVersion`, `missionStatus` and `nativeChecks`. The queue change is a comment. The pipeline and the single-writer rule are unchanged.

Rechecked 2026-11-15 (UTC) against a test-only change in `control.rs` and `container_egress.rs`: two unit tests no longer depend on the scratch directory sitting outside a mission directory, so they pass under the contract gate's `TMPDIR`. No behaviour described here changed.

Rechecked 2026-11-14 (UTC) against the grant decision binding fixes: a pending grant request records the sequence number of its `grant.requested` event, and a grant decision that names a sequence number or kind is refused as superseded when either no longer matches the pending request. A decision that names neither still matches on target text. The pipeline described here is otherwise unchanged.

Rechecked 2026-11-13 (UTC) against the push preflight: `kranz exec --push <remote>` now checks the remote (configured, no armed local config, no `::` remote-helper URL, reachable by a read-only `git ls-remote`) before `MissionEngine::create`, and refuses with exit 4 and no mission created. The preflight and `push_mission_branch` share the same remote checks. The pipeline, the merge steps and the single push path are unchanged.

Rechecked 2026-11-12 (UTC) against the Sgian mission-runner terminal wiring: `MissionEngine::resolve_kind_backend` constructs `AcpBackend::for_mission_worker` for checkout-isolated uncontained ACP workers when `KRANZ_SGIAN_BIN` and `.kranz/serve.grant.key` exist, `runner` binds each `session_id` to its active `run_id`, and worktree sessions outside the Sgian-served root skip the provider cleanly. Pipeline stages and event schemas are unchanged.

Rechecked 2026-11-11 (UTC) against queue timing: queueing a mission now also writes a `runs/queue-receipt.json` (time queued, and the mission running then), read only by `kranz queue --timing`. Queue order, claims and the pipeline stages are unchanged.

Rechecked 2026-11-11 (UTC) against the lock split: the run lock still admits one mission per repository; the merge lock is separate. Pipeline stages and their order are unchanged.

Rechecked 2026-11-11 (UTC) against the second audit round: the findings-conversion turn takes validator findings inside an untrusted-text fence; `kranz exec` prints planner questions with control characters shown as escapes; mission ids beginning with a dot or containing control or whitespace characters are refused. Pipeline stages and their order are unchanged.

Rechecked 2026-11-11 (UTC) against the evidence and containment fixes: the orchestrator digest holds each item to one line and labels recent decisions as a record; session cleanup kills the leader's descendant tree as well as its process group; workspace commands get the ssh agent and operator git config only by two-party consent. Pipeline stages and their order are unchanged.

Rechecked 2026-11-11 (UTC) against the base-policy merge check: the hosted merge takes an optional `acceptBasePolicy` digest and refuses an unaccepted change to `.kranz/merge-gates.json` or `.kranz/secret-allowlist` on the base before any gate runs. Pipeline stages and event schemas are unchanged.

Rechecked 2026-11-11 (UTC) against the push-guard and secret-scan fixes: `kranz exec --push` scans `base_sha..<branch tip>` before pushing, and the push refuses repository config that redirects or widens it (`pushurl`, `mirror`, `push.followTags`, `push.pushOption`, `push.recurseSubmodules`, `submodule.recurse`). Pipeline stages and event schemas are unchanged.

Rechecked 2026-11-11 (UTC) against the consent-binding fixes: the GitHub queue label queues a drafted plan only when the operator's global config sets `hooks.autoQueue`, the ticket approve route refuses a mission other than the one the caller reviewed, and unofferable grant targets never park. Pipeline stages and event schemas are unchanged.

Rechecked 2026-11-11 (UTC) against the merge-binding fix: completion seals the validated mission tip in an `orchestrator.decision` before `mission.completed`, and the hosted merge refuses a mission branch at any other commit. Stage order is unchanged.

Rechecked 2026-11-10 (UTC) against the plan-consent and branch-resolution fixes: the approval-time contract lint always runs contained (or is skipped) and gets no passthrough credentials; plan.md lists the plan's command grants and touch set; base and mission branches resolve as `refs/heads/<name>`. Pipeline stages are unchanged.

Rechecked 2026-11-10 (UTC): Added opt-in `SgianTerminalProvider` (`AcpBackend::with_sgian_terminals`) for uncontained host ACP sessions (`sandbox.enforce: off`, refused when combined with contained profiles) using rotated `.kranz/serve.grant.key` (`0600`, gitignored and authority-denied) and signed canonical JSON `ExecutionGrant`s over `sgian ctl`. Pipeline stages, released profiles and event schemas are unchanged.

Rechecked 2026-11-09 (UTC): Merged ACP R4 terminal budgets and v2 host admission onto v0.5.0 main alongside workspace containment and Trajectory Board changes. Pipeline stages and event schemas are unchanged.

Rechecked 2026-11-07 (UTC): Reconciled ACP R4 with current main: upstream tool-call subject tracking and read-only pane contracts coexist with atomic terminal reservations and independent control accounting. Released profiles still refuse terminal capability; pipeline stages and event schemas are unchanged.

Rechecked 2026-11-07 against workspace containment: the provider carries the resolved worker gate policy into bootstrap, readiness and all local data hooks. Commands run through the existing bounded sandbox runner before workers start and between rounds; sandbox resolution failures refuse execution. Lifecycle and event contracts remain unchanged.

Rechecked 2026-11-02 (UTC) against the signal intake pipeline (`docs/scoping/signal-intake.md`): external monitoring signals stop at undrafted `signal-proposal: unconsented` tickets (`queue::enqueue`, draft, approve, and scheduling refuse them until explicit operator consent), `outcomes` adds read-only `signal_consent_latency`, and `paths::open_read_nofollow_weaker_tier` opens canonical parents directly before no-follow leaf resolution. Mission pipeline stages and `events.jsonl` schemas are unchanged.

Rechecked 2026-10-22 (UTC) against P2/P3 engine hardening and contract read-back: `MissionConfig` is shared via `Arc` on `SelectedBackend`, `emit`/`box_future` are outlined to reduce hosted debug stack frames, and review packets project advisory `contractReadbacks` alongside `baselineCandidates`. Pipeline stages and event schemas are unchanged.

Rechecked 2026-10-18 (UTC) against the security and correctness hardening sweep: permission proposals validate before event emission, event-log high-water checks cover full-file reads, and validation/final-gate sub-futures are boxed on the heap. Pipeline stages and contracts are unchanged.

Rechecked 2026-10-12 (UTC): R4 separates command, retention and capture deadlines inside the synthetic terminal provider. Consent reservations, one-use authorities and live entries share atomic capacity accounting; control requests no longer spend consent identities. Production terminal capability remains disabled, with R5 and real-adapter qualification still open.

Rechecked 2026-10-11 (UTC) against the hosted stack headroom change: stream read buffers moved to the heap and large stage futures are boxed where they are awaited. Memory placement only; no stage, gate, permission or invariant behavior changed.

Rechecked 2026-10-06 (UTC): R3 preparation adds optional `sample.usage` inside resource evidence. Old records omit it; kernel high-water marks and effective limits remain separate from configured ceilings. No pipeline stage or released profile changes.

Rechecked 2026-10-06 (UTC) against ACP resource failures (R2). Optional
`resourceEvidence` on worker completion folds into `WorkerRun`; absent evidence
keeps the old serialized shape. The backend supplies namespace-bound observations
through a separate trusted channel, never from peer messages. Memory exhaustion
or the supervisor's session deadline prevents a successful attempt; ambiguous
failures remain `other`. Pipeline stages and permission authority are unchanged.

Rechecked 2026-10-04 (UTC) against ACP profile resource ceilings (R1): a profile revision may declare container ceilings, receipts record the effective values and a `definitionSha256`, and `RoleConfig.acp_profile` is boxed without a serialization change. The pipeline stages are unchanged.

Rechecked 2026-10-03 (UTC) for the completed container-denial fixture scope.
File and network access probes require guest receipts and confirmed cleanup;
production routing, process ownership and mission contracts are unchanged.

Rechecked 2026-09-26: the controlled worker relay now persists progress batches
without waiting for consent. External acceptance refuses omitted changed source,
hidden index flags and uncommitted candidate inputs. Approval controls refuse
ambiguous text; Sgian issuance requires explicit opt-in and enforcement off.

## The one invariant

Rechecked 2026-09-26 for review remediation: Sgian worker credentials require
an explicit installed absolute helper and `sandbox.enforce: off`. PATH discovery
is disabled; enforced workers never receive this host-control authority. Issuance
and revocation use the blocking pool and bounded subprocess supervision, including
best-effort cleanup for dropped futures. Failed revocation and engine death still
require operator reconciliation. See [Sgian coordination](../../sgian-coordination.md).

A sequential worker interrupted by Pause returns to the outer idle loop after
recording its existing commits and closing live permissions. It must not enter
checkpoint, judgment or respawn while paused. A later permission click cannot
revive the old peer; explicit resume starts with the recorded partial work.

`events.jsonl` (append-only JSONL, one `Event` per line) is the sole source of
truth. Everything else — `MissionState`, `state.json`, the dashboard — is
derived by folding that log. If you change how state is computed, change the
[reducer](../../../crates/engine/src/reducer.rs), never the on-disk state; a
reader can always rebuild. See [`crates/engine/src/paths.rs`](../../../crates/engine/src/paths.rs)
for the per-mission directory layout (`.kranz/missions/<id>/`). The same module
resolves the global kranz dir (`$KRANZ_HOME`, else `~/.kranz`), which holds the
per-repository authority key, seal floors, and high-water marks. They live
outside the repo because that is the one place an agent with repo write access
cannot reach.

`plan.approved` also pins optional `reviewerIndependence` requirements. They
fold into the mission separately from live config; revisions cannot replace
them. New `worker.spawned` records carry resolved backend provenance alongside
the model, including sequential, buffered parallel and pool runs. Missing
provenance never satisfies a strict review requirement. See
[config composition](../../config-composition.md#reviewer-independence-reviewerindependence).

An explicit Claude executable selection is authoritative: `claudeBinary` takes
precedence over `KRANZ_CLAUDE_BIN`, and a failed probe returns its cause without
selecting a different installed executable. PATH and well-known locations are
searched only when neither override is present.

Accounting groups token use and estimates missing cost from the recorded run
backend; reported cost, including zero, remains authoritative. Legacy runs
retain each consumer's existing configuration fallback. Milestone block/lift
events now carry optional typed ownership and causes. A present context controls
automatic workspace recovery; only old events without it use the historical
message fallback. Display wording cannot grant a new typed block an automatic
lift.

## Recorded outcome reasons

`outcomes::reasons` adds a versioned read-only mapping of explicit event causes.
Authentication blocks, reported checker findings and human/policy boundaries
remain distinct; ambiguous diagnostics remain unknown. The activity cohort
counts each mission once per task class and category, retains earlier attempts,
and reports current reducer status separately. CLI, API, dashboard and the
existing evidence bundle share the fold. It grants no authority and changes no
mission state. See [recorded outcome reasons](../../outcome-reasons.md).

## Human review projection

`review_packet::compute_review_packet` folds the sealed log and verifies retained
evidence against the observed candidate. Its Git inventory includes dirty and
untracked paths through the existing hardened, bounded read helpers. The CLI,
dashboard and on-demand report share this projection; it creates no mission
state, consent or validator input. Missing worktrees retain a committed diff
without claiming current check freshness. See [review packets](../../review-packets.md).

## Log rules (event_log.rs)

- **Single writer.** One engine process owns the log, guarded by a lock *file*
  `events.jsonl.lock` (not POSIX advisory locks, so Windows stays first-class),
  acquired via `EventLog::acquire`. A dead holder is detected by `kill(pid,0)`
  (`OpenProcess` on Windows) plus a process-identity token that proves pid
  reuse; a live/unknown holder is
  honored unless an explicit `LockForce` tier steals it. Two engines on one log
  is the cardinal sin the whole liveness dance exists to prevent.
- **Contiguous seq.** `seq` starts at 1 and increases by exactly 1 (assigned by
  the writer). `parse_log` refuses any gap/duplicate as `LogCorruption`. Only an
  unparseable *final* line is tolerated (torn write) and repaired on acquire.
- **Line integrity.** Each sealed line carries `h`, a sha256 chain over the
  version prefix, previous line's `h`, and this event's canonical bytes, and `m`,
  an HMAC of `h`
  under the repository authority key. `parse_log_bytes` verifies both, so every
  reader inherits the check; seq and mission id are checked first, so a plain
  gap still reports as a gap. The chain alone only catches accidental
  corruption, since a rewriter can recompute it; `m` is what defeats a same-uid
  forger. Unsealed legacy lines are tolerated only below the mission's **seal
  floor**, the seq the first keyed writer recorded outside the repo; at or above
  it an unsealed line is a forgery, and integrity may never be dropped mid-log.
  New lines carry `v:2`: numeric parsing preserves floating-point bits, object
  keys are sorted, and the hash input starts with `kranz.event-log.v2\n`.
  Lines without `v` retain legacy numeric parsing and the unprefixed hash;
  valid old records can be continued without rewriting their bytes. A missing,
  changed, or unsupported version cannot turn a v2 seal into a legacy seal.
- **No silent rollback.** Truncating the log at a line boundary can leave it
  internally valid. `read_events_checked` rejects a log ending below the seq
  recorded in `state.json` or the out-of-repo high-water mark. REST and
  WebSocket reads check the full history before applying a cursor. These
  checks matter because three gate decisions
  read the log back mid-run, so a forged append or a rollback is a live consent
  bypass, not just an audit problem (the 2026-09-01 adversarial audit).
- **Durability asymmetry.** Lifecycle events are write+flush+fsync per append;
  `worker.message` stream deltas are buffered and drained by throttle age
  (`event_stream_throttle_ms`). Losing buffered deltas on a crash is
  recoverable; losing a lifecycle event is not.
- The write boundary scrubs secrets from every string payload and appends
  `secret.redacted` audit markers (`append_with_redaction_audits`). Sealing
  runs after the scrub, so `h` covers the bytes that actually land on disk.

## fold == apply, and state.json is a cache

`reducer::fold(events)` builds `MissionState` from scratch: `initial_state`
from `mission.created` (must be event 1), then `apply` for each subsequent
event. `apply` asserts `event.seq == state.last_seq + 1` and mutates in place.
The property `fold(events) == fold(first) + repeated apply(...)`, and
determinism, are proptest-checked (`fold_equals_incremental_apply_and_is_deterministic`
in [reducer_test.rs](../../../crates/engine/tests/reducer_test.rs)), so the live
engine maintains state incrementally while any reader rebuilds byte-identical
JSON. `write_snapshot` writes `state.json` via temp-file + fsync + atomic
rename; it is a rebuildable cache, not authority.

`apply` also refuses events that cannot have come from the path that emits
them. `plan.approved` folded onto a mission that is not `Planning` is ignored
with a warning (the seq still advances) rather than replacing the milestone
set, the contract, the touch set, and the command grants wholesale. It is the
sibling of the parked-request cross-check the grant arms already had, pinned by
`a_forged_late_plan_approved_is_ignored` in
[reducer_test.rs](../../../crates/engine/tests/reducer_test.rs). Ignoring
rather than erroring is deliberate: one bad line must not make an existing
mission permanently unreadable.

The engine funnels every state change through `MissionEngine::emit`
(append → `reducer::apply` → `write_snapshot`) so log/state/snapshot never
drift. Events that `runner::run_worker`/`run_validator` append directly are
folded back in by `catch_up` (flush, `read_events_after(last_seq)`, apply,
snapshot) right after each run.

## MissionState shape

`MissionState` (types.rs) holds `mission` (goal, pinned `base_sha`, milestones,
status), a `runs` BTreeMap (deterministic serialization), token/cost totals,
pending messages/revisions/grants/questions, capped `recent_decisions`, live
`config`, workspace/provenance projections, and `last_seq`. Mission →
milestones → features is the work tree; full `WorkerRun` records live in
`runs` (features hold run-id refs).
`types.rs` and `events.rs` are marked CONTRACT FILEs: report needed changes,
don't edit them in an implementation phase.

## Lifecycle

`MissionStatus`: `Planning → Approved → Running` (also `Paused`/`Blocked`/
`Validating`) → terminal `Complete`/`Failed`/`Abandoned` (`is_terminal_status`).
Conceptual stages and where they live:

- **Draft / review plan** — `create` emits `mission.created` (Planning);
  `approve_plan` validates, pins `base_sha` at approval, commits `plan.json` +
  `plan.md` to the mission branch, and emits `plan.approved` (Approved).
  CLI and hosted ticket drafts reserve the slug and mission link under a
  shared file lock before starting the planner. A cancelled draft restores
  the prior state only if it still owns the reservation and is unqueued.
  Signal tickets require a matching consent receipt in the verified ledger
  at draft and queue admission. Headless `exec` also checks signal consent.
- **Queue** — approval *enqueues* rather than starting; the
  [queue](../../../crates/engine/src/queue.rs) is per-repo, priority-ordered
  files under `.kranz/queue/`, since missions share one working tree and at most
  one runs at a time. `claim_front_when_repo_free` claims the front entry under
  a repo-wide busy guard; `auto_work` drains automatically. A headless external
  producer can use `kranz exec --enqueue` to create a ticketless approved
  mission without running a worker. When it supplies the source flags, kranz
  persists `enqueue-source.json` before queue visibility so the producer can
  reconcile the eventual terminal state even after the queue entry is claimed.
- **Drain / run** — `MissionEngine::run` → `run_loop` (below).
- **Deliver** — workers commit on the mission branch; `final_gate` +
  `complete_mission` in
  [finalization.rs](../../../crates/engine/src/orchestrator/finalization.rs)
  verify completion eligibility, write the report, and emit `mission.completed`.
- **Gated merge / land** — [`merge::merge_mission`](../../../crates/engine/src/merge.rs)
  refuses a dirty tracked tree, scans the mission's commit history for
  secrets, creates a merge commit in a detached worktree and runs the gates
  there. It fast-forwards the local base to that tested commit. The separate
  `kranz exec --push` path in [exec.rs](../../../crates/cli/src/exec.rs)
  requires a matching validated tip and pushes the scanned object ID through
  the hardened Git handle.

## The run loop (orchestrator.rs `run_loop`)

Before the loop, preflight and routing/standards ownership checks are surfaced,
then the pinned workspace provider provisions and runs bootstrap/readiness.
Each iteration drains control. Control files carry a `sig` HMAC under the
repository authority key, and `drain` quarantines an unsigned or wrongly signed
file to `.bad` instead of applying it; a `config-change` that arrives this way
is further held to the runtime-knob allowlist (`PatchSource::Inbox`), so
consent-bearing keys still need an operator surface. The loop then returns on
Complete/Failed; parks while Paused
or while a revision/capability grant awaits a human decision; then finds the
first incomplete milestone (none ⇒ `final_gate`). A Blocked milestone is
re-measured first: when its latest block carries the typed cause engine/disk
(never matched by reason text), `handle_blocked` re-reads free space on the
worktree volume and, if it is at or above the live `diskFloorBytes` floor (or
the floor is 0), records an `orchestrator.decision` naming the measured free
space and floor, emits `milestone.unblocked` with block context engine/disk,
and continues from the boundary that blocked — validation re-runs, or the
first feature starts — spending no fix cycle and respawning no worker;
otherwise it records the current figures and the milestone stays blocked.
Every other block still waits for guidance; queued messages consult the
orchestrator; a Pending milestone
records `start_sha`; then the next feature runs or the milestone enters
`validation_round`. Parallel batches remain opt-in via
`max_parallel_workers > 1`.

So the loop walks **milestones → features → workers → validators → judgement**:
`run_feature` runs the worker (bounded respawn, with one uncounted respawn per
feature for a run that ended with its command in the background; dirty-tree
discipline; a JSON judgement turn), then refreshes protected Git handles before inspecting the
delivered tree. Every local Git invocation rechecks the handle's original
driver boundary and refuses new driver names or conditional includes. Sequential
features pin their baseline in `feature.progress` before execution and retain
cumulative commit receipts across retries and process resume. Removed recorded
commits fail closed; a failed feature with retained work cannot be implicitly
replaced as a commitless proposal. The additive schema and legacy behavior are
recorded in the [contract change](../../reviews/2026-09-05-feature-progress-contract.md).
`validation_round` runs scrutiny + functional validators (skippable only when
the approved policy permits) plus a deterministic out-of-contract-write sweep,
converts findings to fix-features or waives them (blocking at
`max_fix_cycles_per_milestone`). A contract assertion may name the plan
milestone that must satisfy it; a round still runs an assertion not yet due
by that round, but records its result and any citing finding record-only
(`validation.assertion.notdue` / `validation.finding.notdue`) instead of
letting it block — see [milestone-scoped assertions](../validation/gates.md#milestone-scoped-assertions).
`final_gate` fails an empty deliverable outright — zero non-meta commits in
`base_sha..HEAD`, or non-meta commits whose net diff against `base_sha` is
empty once mission-record paths are excluded (a commit plus its revert, or an
`--allow-empty` commit) — runs `check:"command"`
assertions itself and sends `agent-judgement` assertions to the orchestrator
against the `base_sha..HEAD` diff. Roles: `Orchestrator`, `Worker`,
`ValidatorScrutiny`, `ValidatorFunctional`.

With approved reviewer requirements, milestone closure (including a model's
skip), the final gate, and mission completion all require successful compatible
review evidence from the latest relevant validation round. New work, changed
review context, or validator tamper invalidates that evidence; a revision that
only changes pending work preserves unaffected completed-prefix reviews.

Every mission must preserve a clean candidate through final gates and lesson
preparation. Checkout drift blocks completion. With reviewer independence
enabled, drift also starts a new validation epoch. The engine may add one
direct child commit limited to the report, mission index and recorded lesson
paths. After external checks it rechecks the candidate and branch before
recording the validated tip and emitting `mission.completed`.

Every execution turn receives a freshly rendered durable-state digest,
including the current repair cap, used cycles and remaining rounds per
milestone. Lowering the cap below usage renders zero remaining without
rewriting history. The same policy reaches streaming, single-shot and reseed
contexts, superseding earlier planning/research observations. Exhaustion
bounds further repair rounds; it does not establish that a finding may be
waived or that the contract passes. A capped local executor retains its
existing one-time escalation to frontier; a capped frontier executor blocks
when another repair is requested.

## The dispatch pool (`workerCandidates`, KRZ-303)

With ≥2 entries in `workerCandidates` (`[{backend, model}, …]`, validated like
role selections; mutually exclusive with `maxParallelWorkers > 1`),
`run_feature` instead forks to `run_feature_dispatch_pool`: ONE unit of work
(the feature) runs on ALL N configured backends concurrently — one git
worktree per stream (`kranz-pool-*` dirs, `kranz/pool/<mission>/<feature>-c<i>`
branches, kept as the deliverables), the M3 buffered/replay single-writer
idiom. Each stream's `worker.spawned` carries an additive `candidate` link
(`{unit, index, count, backend}`) tying the sibling set to the unit; one
stream's failure never aborts its siblings — every terminal state is recorded.

Three freeze properties (the positioning ADR's 2026-07-31 boundary gloss),
enforced in code, not just docs:

1. **Outputs are candidates for judgement — never a winner.** The pool path
   calls no judgement turn, emits no `feature.completed`, selects/ranks/merges
   nothing; the milestone blocks for the human judgement act (surfaced by the
   `divergence-first-class-event` follow-up). A re-dispatch guard never
   silently re-fans a recorded unit.
2. **The claimed value is divergence for scrutiny — never throughput.** All N
   streams run the SAME unit; there is no "run N to go faster" path, and a
   candidate whose backend is unavailable fails its own stream loudly (no
   claude fallback) rather than silently duplicating a sibling's backend.
3. **The cost multiplier is explicit in consent.** `cost::estimate` multiplies
   worker runs by N; plan.md's "Dispatch pool" section names N and the
   candidates and states that the per-mission budget applies to the SUM.

Empty pool ⇒ the sequential path is byte-identical (regression-tested).

## Resumability

`MissionEngine::resume` uses a first checked read and fold for lock settings.
It acquires the single-writer lock, checks and folds the log again to recover
the latest `MissionState`, recovers the last orchestrator SDK session
ID for `--resume`, reaps per-feature crash-leaked worktrees/branches, and
re-snapshots. The integration worktree is retained, including its index and
uncommitted repair files. Setup verifies that the path is a registered worktree
of this repository on the expected mission branch before reusing it; an
unexpected path or branch is refused without deleting evidence. Errors also
retain the integration worktree for recovery. Abandoning a mission
(`mission_catalog::abandon_mission`) or removing its directory (`kranz clean`
and the server's delete route, through
`mission_catalog::remove_worktrees_of_terminal_mission`) ends any chance of
that resume, so both reach `orchestrator::remove_clean_mission_worktrees`:
every worktree registered in the repository under this mission's directory
name and on one of its branches is removed if `git status --porcelain
--ignored` prints nothing in it, with `git worktree remove` without `--force`,
so one that holds a modified, untracked or ignored file is kept and reported,
and no branch is deleted. Neither path removes anything when the last engine
did not release the mission lock (abandon took the lock over, or a lock file
is still present at delete), because a worker of that engine may still be
running in a worktree. No
agent session starts here — sessions are lazy. Because state is a pure fold, a
killed engine loses nothing durable: the run loop's status/feature checks pick
up exactly where the log left off. Guard this: `dry_run_revised_plan` validates
a revised plan against a clone *before* emit, because `emit` appends before it
folds — an event the reducer would reject would otherwise brick the mission on
every future load.

`exec`, `run`, and `work` catch Ctrl-C so their mission futures unwind and the
event-log lock is released. Native backend sessions kill their own process
groups on drop, covering cancellation paths that do not reach async `abort`.
This matters because agent processes use separate process groups and would
otherwise survive the CLI's default signal exit.

Claude streaming results report cumulative cost but per-turn token usage. The
backend converts cost to a per-turn delta before `worker.completed` adds it
to mission totals. Raw provider totals remain in the transcript. Conversation
resets start a new segment; missing or zeroed crash results do not erase prior
spend. A resumed process starts a fresh ledger. Existing event logs stay intact.

## Qualified ACP workers

Rechecked 2026-09-25: `kranz-acp` now owns protocol framing and session state.
`backend_acp` still owns credential filtering, event mapping, live consent,
deadlines and supervised cleanup; profile admission is unchanged. The threaded
consumer is a synthetic runtime proof, not Sgian integration. The terminal
fixture uses a separate asynchronous operation queue, exact-action consent,
scoped handles and a subreaper inside the owned namespace; only a private test
constructor enables it. Started, exited and namespace-cleanup receipts are
separate from the wire response and permission-delivery receipt. See
[shared ACP ownership](../../scoping/shared-acp-client.md).

An operator-only `worker.acpProfile` admits the reviewed Claude/Codex container
profiles to ordinary worktree missions. It fixes guest argv, image, explicit
file credential, startup settings and configured egress; defaults remain
unchanged. Extra mission grants cannot widen that fixed egress set; the refusal
names the boundary without printing destinations or reading credentials.
Filtered Docker egress additionally requires a recognized stable daemon >=25.0.5
as a conservative DNS prerequisite. Cache mounts remain readable and the relay
shares its allowlist with default-bridge peers; the host/daemon is trusted, not
a hostile multi-tenant boundary. Generic enforced ACP, validators, session resume and dispatch-pool
profiles are refused. The profile supplies a private HOME with an unmounted
private parent. Existing permission, checkpoint and event machinery remains
in use; engine-run checks use the same image offline without the worker login.
The synthetic mission reaches local merge and export; bounded S7 defect/repair
and live worker evidence are recorded in the acceptance reviews. Controllers
and reviewers in those live runs were scripted. Contained single-shot completion
closes input, lets the trusted supervisor stop lingering peers after a one-second
grace, and requires the Docker client's status within five seconds. A delayed
or missing failure status cannot become successful forced cleanup. See
[ACP containment](../../acp-containment.md).

## Live one-call consent

ACP workers relay `permission.requested` to the engine writer while their output
continues to drain. The broker binds the request to the approved plan, current
policy, run, workspace and exact action/options. It persists `permission.resolved`
before sending a response; `permission.response-recorded` says sent or uncertain,
not that a tool completed. `permission.closed` preserves why a request can no
longer be answered. These events fold into `MissionState.permissions`.

Replay recreates records, never response handles. Resume closes orphaned calls.
Expiry closes only the affected request; its backend deadline ends that session
without cancelling sibling candidates. During an active batch only exact
permission answers and noninterrupting messages apply immediately. All other
controls cancel and join the batch before processing, even when a control later
proves stale or ineffective. This preserves inbox order and mission authority.
See [one-call consent](../../acp-live-permissions.md) and
[the broker](../../../crates/engine/src/orchestrator/live_permissions.rs).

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
