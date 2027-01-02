---
title: Inviolable invariants
owner: agent
freshness: check-on-touch
last_verified: 2027-01-01
verified_against:
  - crates/engine/src/approval.rs
  - crates/engine/src/build_output.rs
  - crates/engine/src/config.rs
  - crates/engine/src/disk_footprint.rs
  - crates/engine/src/contract_standard_gates.rs
  - crates/engine/src/command_output.rs
  - crates/engine/src/permissions.rs
  - crates/engine/src/contract_timeout.rs
  - crates/engine/src/contract_lint.rs
  - crates/engine/src/contract_scope.rs
  - crates/acp/src/lib.rs
  - crates/acp/src/terminal.rs
  - crates/engine/src/acp_terminal.rs
  - crates/engine/src/backend_acp/terminals.rs
  - docs/scoping/shared-acp-client.md
  - crates/engine/src/container_egress.rs
  - crates/engine/src/orchestrator/live_permissions.rs
  - crates/engine/src/review_packet.rs
  - crates/server/src/lib.rs
  - crates/engine/src/acp_worker.rs
  - crates/engine/src/acp_resources.rs
  - crates/engine/src/backend_acp.rs
  - crates/engine/src/reviewer_independence.rs
  - crates/engine/src/sandbox_container.rs
  - crates/engine/src/sandbox_container/mount_proof.rs
  - crates/engine/src/sandbox_container/mount_proof/tests.rs
  - crates/engine/src/control.rs
  - crates/engine/src/paths.rs
  - AGENTS.md
  - docs/design.md
  - crates/engine/src/git_ops.rs
  - crates/engine/src/git_process.rs
  - crates/engine/src/event_log.rs
  - crates/engine/src/orchestrator.rs
  - crates/engine/src/orchestrator/finalization.rs
  - crates/engine/src/merge.rs
  - crates/engine/src/merge_gate.rs
  - crates/engine/src/sandbox.rs
  - crates/cli/src/exec.rs
  - crates/engine/src/scrub.rs
  - crates/engine/src/types.rs
  - crates/engine/src/contract_sweep.rs
  - crates/engine/src/pack.rs
  - crates/engine/src/reducer.rs
  - crates/engine/src/events.rs
---

Rechecked 2027-01-01 (UTC) against the audit's Low fixes in `crates/engine/src/paths.rs`. A seal floor file reading `0` now seals from the first seq instead of none. The floor still sits beside the authority key and no invariant moved.

Rechecked 2026-12-31 (UTC) against the audit's Medium fixes. `PlanApproval` gained a replay check and no field, and no event changed, so the contract files stay additive. The evidence reader resolves a branch recorded as `heads/<name>` to `refs/heads/<name>`, as `branch_tip` already did. No invariant changed.

Rechecked 2026-12-31 (UTC) against the pre-release audit fixes. `MissionConfig` gains one `#[serde(default)]` field, `localRouteAdmitted`, which no file or patch may set, so `types.rs` stays additive and no event changed. A sealed `v:2` line must now equal its canonical form, which tightens the sealed-log rule without relaxing a hash check. Routing no longer sets the operator's worker-floor consent. No invariant changed.

Rechecked 2026-12-29 (UTC) against `events.rs` and `approval.rs`.
The optional approval record is omitted when absent, preserving historical
event bytes. The engine records the authenticated route. That record grants
no permission to queue, start or merge a mission.

Rechecked 2026-12-29 (UTC) against `crates/engine/src/types.rs`,
`crates/engine/src/config.rs` and `crates/engine/src/orchestrator.rs`.
`RoleConfig` gains one optional `#[serde(default)]` key, `localModel`,
declared last so positional role sequences keep their layout. No event
changed, so the contract files stay additive. No invariant changed.

Rechecked 2026-12-28 (UTC) for 0.7.1. Git handoff checks for ambiguous remote names, and queue operations keep directory handles. The delivery, consent and isolation rules are unchanged.

Rechecked 2026-12-27 (UTC) against the Beta 7 security audit remediation: multi-URL remote pinning and `http.sslVerify` refusal in `git_ops.rs`, Seatbelt session PTY/terminal denies and `serve.addr` authority protection in `sandbox.rs`, strict `(pid, generation, token)` fencing across `EventLog::flush`/`Drop`, fail-closed `.kranz/` layout anchoring in `paths.rs`, CTR-3 parity in `acp_container.rs`, and bounded no-follow writes in `orchestrator.rs`, `queue.rs`, and `pack.rs`. The invariants in this note still hold.

Rechecked 2026-12-26 (UTC) against the security audit fixes in this release: macOS gates lose Keychain, Mach registration, IOKit and default pseudo-terminal access (`gatePty` or a `pty-script` contract grants it), every profile denies the clipboard, `runs/pty-transcripts` is session-denied, planning prompts fence repository knowledge and lessons, `workspace.provider` is operator-only, the Slack bridge no longer falls back to a sole healthy repository, and event log appends check the lock holder's token. The statements in this note still hold.

Rechecked 2026-12-26 (UTC) against `crates/engine/src/orchestrator.rs`,
`paths.rs` and `review_packet.rs`. The engine no longer follows a link
at a mission record or its directory when writing a checkout, which keeps
a worker's writable tree from redirecting engine writes. The review packet
lists pty-script commands and steps. The invariants are unchanged.

Rechecked 2026-12-24 (UTC) against `crates/engine/src/sandbox.rs`. The
Seatbelt profile now denies every process-information operation that names
a process outside the sandbox. No invariant in this note changed.

Rechecked 2026-12-20 (UTC) against `crates/engine/src/sandbox.rs`. The
Seatbelt profile now denies per-process information for processes outside
the sandbox. No invariant in this note changed.

Rechecked 2026-12-14 (UTC) against the gate, sandbox and log changes.
A detached command checkout excludes worker build residue. Approval and
revision decisions pin the plan records. The original deliverable checks
still run before final assertions. Strict lesson receipt verification adds
no field to the public event or type contracts. See
[local sandbox limits](../../acp-containment.md) for platform coverage.

Rechecked 2026-12-13 (UTC). The new private `request_json` module in
the server validates JSON object requests. Authentication, approval
requirements and the event contract are unchanged.

Rechecked 2026-12-12 (UTC) against the final checkout checks, event-log
rollback protection and the Git publication path. Every mission must
preserve the candidate through validation. The explicit cloud handoff
scans the history and pushes the verified object ID.

Rechecked 2026-12-10 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`, against new comments and test-only additions in `crates/engine/src/sandbox.rs`: `bubblewrap_args` now carries a comment explaining why a read-write rebind of a writable root that is an ancestor of the operator's Cargo cache cannot leave that cache writable, backed by new tests (including a Linux live-bubblewrap test and a HOME/TMPDIR contract-home variant) that settle this by proof rather than code reading. No invariant changed.

Rechecked 2026-12-10 (UTC) against the tree-size walk change in
`disk_footprint.rs`: pending child directories are now held as names
rather than open handles (open handles bounded by tree depth, not width),
and `complete: false` is now also reported when a directory could not be
opened or listed, or an existing root could not be opened. A missing root
is still `{bytes: 0, complete: true}`, and a directory that vanishes
mid-walk is skipped. No invariant changed: the no-follow property and the
existing deadline and entry-count limits are unchanged.

Rechecked 2026-12-10 (UTC) against the build-output-dirs hardening in
`build_output.rs`, `config.rs` and `git_ops.rs`: `validate_build_output_dirs`
now refuses a backslash in an entry (`/` is the only separator); removal
refuses an entry whose on-disk spelling differs component-by-component from
the configured entry (`SkippedNameMismatch`); and the tracked-file count
(`GitRepo::ls_files_tracked_count`) wraps `rel_dir` in `:(literal,icase)` so
it covers exactly the one path removal opens, literally and
case-insensitively, never a glob. A tracked-file check that errors now
removes nothing and records the error as its reason
(`TrackedCheckFailed`) rather than being silently treated as tracked. The
build-output bullets below are updated to match; no invariant moved.

Rechecked 2026-12-08 (UTC) against the build-output reclaim step
(`orchestrator.rs`'s `reclaim_build_output`, which wires the pre-existing
`build_output.rs` into the milestone boundaries): the
engine may now delete files without per-action human consent — see the new
"Build output reclaim" section below for the full list of limits. This
widens what the engine may do under operator configuration; no other
invariant changed. See `architecture/mission-pipeline.md` and
`validation/gates.md`.

Rechecked 2026-12-07 (UTC) against the disk-floor resume change
(`orchestrator.rs`'s `handle_blocked`, `disk_footprint.rs`,
`escalation_metrics.rs`): a milestone blocked with the typed cause
engine/disk is re-measured on the next run and, once free space is back at
or above the live `diskFloorBytes` floor, continues deterministically — the
engine records the measured free space and floor as an `orchestrator.decision`
and the resume is not counted as an operator intervention. Every other block
still reaches the operator-consult path unchanged. No invariant changed: the
engine still never acts without a recorded decision, and nothing here widens
what the engine may do without human consent beyond the already-approved
disk-floor measurement. See `architecture/mission-pipeline.md` and
`validation/gates.md`.

Rechecked 2026-12-07 (UTC) against the `standardGates` config key
(`types.rs`'s `MissionConfig::standard_gates`, one additive
`#[serde(default)]` field, contract files stay additive-only), the new
approval-only `uncovered-standard-gate` report
(`contract_standard_gates.rs`, new, wired into `orchestrator.rs`'s
`approve_plan`, advisory — approval is never refused over it), and its name
added to `pack.rs`'s `RESERVED_GATE_NAMES` (a pack still cannot claim an
engine floor gate name). No invariant changed. See
`docs/notes/contract-standard-gates.md`.

Rechecked 2026-12-06 (UTC) against the four trust-source changes: `final_gate` now also fails a mission whose net diff `base_sha..HEAD`, excluding mission-record paths (`contract_sweep::is_mission_record_path`), is empty even though non-meta commits exist (a commit plus its revert, or an `--allow-empty` commit); the orchestrator re-seed and the mission report now take the approved plan from the latest `plan.approved`/`plan.revised` event in the sealed log rather than `plan.json` on disk; an `orchestrator.decision` now clears queued operator messages only per its optional `consumedUserMessages` field, so engine-written decisions leave the queue alone and only the consult and blocked-milestone turns consume what their prompt showed; and a tracked repo-relative `packDir` is now read at the pinned `base_sha` (via `pack::load_for_config_at_ref`) for run start, worker/validator prompts and the final gate's pack gates, while absolute and untracked packs still load from disk. `docs/knowledge/validation/gates.md`, `docs/pack-contract.md` and `docs/notes/empty-deliverable-safety-net.md` describe these. No invariant changed; the empty-deliverable gate and the event-log invariants are tightened, not relaxed.

Rechecked 2026-12-06 (UTC) against the milestone-round harness-fault rule: `orchestrator.rs` now blocks a validation round when a due contract command could not start, was rejected by the shell, or fails with the same digest after a fix cycle, and `findings.rs` documents that `command-assertion` findings also come from milestone rounds. `validation/gates.md` describes the rule. Nothing this note states changed.

Rechecked 2026-12-05 (UTC) against the mission disk footprint change: `types.rs` gained the operator-only `diskFloorBytes` setting and the `disk` block cause, and `config::load` applies the 5 GiB default. Nothing this note states changed.

Rechecked 2026-12-04 (UTC): the commit landing this note's changes recorded
at 2026-12-04 UTC (past midnight); nothing further changed.

Rechecked 2026-12-03 (UTC) against the kept-output artefact for failed
contract commands (new `command_output.rs`, `permissions.rs`, `sandbox.rs`,
`sandbox_container.rs`, `types.rs`, `event_log.rs`, `orchestrator.rs`,
`orchestrator/finalization.rs`): a failing contract `command` assertion's
fuller stdout/stderr tail is now written to an uncommitted
`runs/contract-output/` file, read-denied in every sandbox profile and by
an agent permission deny, created before any session spawns. This extends
the existing child-containment and deny-by-default posture to a new path —
no fail-closed/fail-open invariant moved, and the deny does not survive
`dangerouslyAllowAll`, same as every other authority file.

Rechecked 2026-12-03 (UTC) against the serve hardening change in `crates/server/src/lib.rs`: the token gate now requires mutation authority on every protected method that is not GET or HEAD (PUT, PATCH and DELETE included), where it used to name POST only. Read gating is unchanged. No invariant changed.

Rechecked 2026-11-27 (UTC) against the worker deny-grant change in `orchestrator.rs`: a worker is offered a grant to lift a deny rule only for the command whose denial stopped its session (`RunOutcome.stopping_denied_command`), and otherwise the engine records one decision and the run goes to the normal judgement and respawn budget. Nothing this note states changed.

Rechecked 2026-11-25 (UTC) against the milestone tag change (`milestone_tag.rs`, `git_ops.rs`, `orchestrator.rs`, `events.rs`): a milestone completed again after a reopen moves its local `kranz/<mission>/<milestone>` tag to the commit that passed, and `milestone.completed` gained optional `tagCommit`, `retaggedFrom` and `staleTag` fields. The event fields are additive with serde defaults, the engine still writes only local refs, and tagging still cannot fail a mission. No invariant moved.

Rechecked 2026-11-24 (UTC) against a test-only change in `contract_lint.rs`: the lint timeout summary test gives its second run its own scratch directory, so the copied Windows sleep fixture is not overwritten while still open. No invariant changed.

Rechecked 2026-11-23 (UTC) against the configurable contract-command timeout
(`contract_timeout.rs`, `contract_lint.rs`, `reducer.rs`, `planning.rs`,
`orchestrator.rs`, `orchestrator/finalization.rs`, `types.rs`): a contract
`command` assertion's wall-clock limit is now resolved from its own
`timeoutSecs`, else the operator-only `contractCommandTimeoutSecs` config,
else 600 seconds, capped at 14400; a timeout still produces a critical
`command-assertion` finding, never a pass. `MissionConfig` gains one
additive `#[serde(default)]` key. No invariant changed.

Rechecked 2026-11-23 (UTC) against the fix-id change: `findings.rs` picks a fix feature's id cycle as the next free one on the milestone (`next_fix_cycle`), so a repair or a tier escalation no longer reuses an id; `orchestrator.rs` gained comments and tests only. No invariant changed.

Rechecked 2026-11-22 (UTC) against `contract_scope.rs`: the `#[allow(dead_code)]` lines on `due_index` and `is_due` are removed, since the validation round calls both. No invariant changed.

Rechecked 2026-11-21 (UTC) against the worker `git stash` deny: `docs/design.md` lists `Bash(git stash*)` in the worker deny set and says how each backend matches a deny rule on a compound command line; `backend_acp.rs` and `backend_acp/terminals.rs` gained tests only. No invariant changed.

Rechecked 2026-11-19 (UTC) against `contract_scope.rs`, `orchestrator.rs` and
`types.rs`: `Assertion` gains one optional, additive `milestone` field, and
not-yet-due command/pty results and findings are recorded via two new
record-only event kinds instead of reaching `contract_results` or
`convert_findings`. No invariant changed.

Rechecked 2026-11-18 (UTC) against two small changes: `AGENTS.md`'s Even G2 command line now runs `scripts/check-npm-audit.py` in place of `npm audit --audit-level=high`, and a test in `sandbox.rs` measures the canonical temp path for its unix-socket length guard. No invariant changed.

Rechecked 2026-11-17 (UTC) against the grant wait and stall record in `types.rs`, `orchestrator.rs` and `runner.rs`: `MissionConfig` gains one optional `#[serde(default)]` key, `grantRequestTimeoutSecs`, and no event changed, so the contract files stay additive. An unanswered grant request is still denied by default; only the length of the wait is configurable. No invariant changed.

Rechecked 2026-11-17 (UTC) against the temp-directory cleanup in `orchestrator.rs`, `git_ops.rs`, `event_log.rs`, `sandbox_container.rs` and `mount_proof.rs`. `kranz abandon` and `kranz clean` now remove a terminal mission's leftover worktrees, but only one that holds no modified, untracked or ignored file, with `git worktree remove` without `--force` and without deleting a branch, so a worktree kept for inspection or holding an uncommitted repair is still never destroyed, and the primary checkout is not touched. They remove none when the mission lock was taken over or a lock file is still present; `EventLog::replaced_an_existing_lock` is a read of the lock generation and changes nothing about how a lock is taken or stolen. In `sandbox_container.rs` the no-follow remover keeps its descriptor-relative walk; it now carries on past an entry it cannot remove and returns the first error, repairs a directory's mode only without following a link on every Unix (the Linux call no longer follows one), and has a variant that checks the type and owner of the top directory on the open descriptor, which session scratch homes use. The empty user git config is still a regular file the engine creates and owns for the life of the process; the `kranz` binary removes it on exit only where no other user can take its name. The `mount_proof.rs` change is one test that restores a directory's mode if it fails. All documented invariants hold.

Rechecked 2026-11-16 (UTC) against the Windows first-run fixes: the lock probe on Windows reports Dead only when no process has the pid or the process has exited, and any other failure stays Unknown, so the rule that uncertainty never reports Dead holds. A steal there is serialized by a named mutex. The review packet's new JSON fields are observations and grant nothing. `kranz exec` still pushes only through `--push`. No invariant changed.

Rechecked 2026-11-15 (UTC) against a test-only change in `control.rs` and `container_egress.rs`: two unit tests no longer depend on the scratch directory sitting outside a mission directory, so they pass under the contract gate's `TMPDIR`. No behaviour described here changed.

Rechecked 2026-11-14 (UTC) against the grant decision binding fixes: a grant decision can now be bound to the pending request's sequence number and kind, and a mismatch is refused without changing the pending request or widening any grant. `types.rs` gained fields only. No invariant changed.

Rechecked 2026-11-13 (UTC) against a test-only change in `agent_env.rs`, `command_exec.rs`, `comparison_metrics.rs`, `knowledge.rs` and `sandbox.rs`: five engine tests no longer depend on where the contract scratch directory lives. No product code changed. The invariants are unchanged.

Rechecked 2026-11-12 (UTC) against the Sgian mission-runner terminal wiring: automatic Sgian terminal wiring remains restricted to uncontained checkout ACP workers with an external `KRANZ_SGIAN_BIN` and `0600` `.kranz/serve.grant.key`, and `terminal/create` evaluates `SessionSpec.disallowed_tools` (including shell `-c` subcommands and `.kranz` authority paths) and ambiguous-display checks before presenting one-call operator consent. Contained profiles and invariants are unchanged.

Rechecked 2026-11-11 (UTC) against the second audit round (mission id check, `kranz exec` question output). No invariant changed.

Rechecked 2026-11-11 (UTC) against the Linux socket mask in the bubblewrap wrap. No invariant changed.

Rechecked 2026-11-11 (UTC) against the evidence and containment fixes: the final gate fails a pty-script assertion whose most recent session failed, and contract-command output reaches the validator inside an untrusted-output fence. No invariant changed.

Rechecked 2026-11-11 (UTC) against the base-policy merge check: a mission still cannot weaken the checks that judge its own diff, and a base-branch policy change made after approval now needs explicit acceptance at merge. This is detection at the merge, not prevention: a checkout-mode worker can still move the base ref itself. No invariant changed.

Rechecked 2026-11-11 (UTC) against the push-guard and secret-scan fixes: the one push path still pushes a single `kranz/*` branch and nothing else, now also against tag-following, submodule recursion and push options, and only after the mission's range passes the secret scan. No invariant changed.

Rechecked 2026-11-11 (UTC) against the consent-binding fixes: a remote comment cannot queue an unreviewed plan unless the operator opted in from the global config layer, and an approved grant means exactly the target shown. No invariant changed.

Rechecked 2026-11-11 (UTC) against the merge-binding fix: the hosted merge lands only the mission commit sealed at completion, and changed paths are read NUL-separated so a quoted filename cannot skip a path-scoped gate. These strengthen the merge invariants; none changed.

Rechecked 2026-11-10 (UTC) against the plan-consent and branch-resolution fixes: base and mission branches are resolved as `refs/heads/<name>` at approval and merge, so a same-named tag cannot stand in for either, and engine-run git ignores replace refs. This strengthens the pinned-base and merge invariants; none changed.

Rechecked 2026-11-10 (UTC): Added opt-in `SgianTerminalProvider` for uncontained host ACP sessions; contained worker profiles and enforced sandboxes refuse it, `.kranz/serve.grant.key` joins authority/sandbox denies and scrubbing, `sgian ctl` invocations run `env_clear`d with bounded terminal output limits, and unconfirmed Sgian cleanup fails closed. All documented invariants hold unchanged.

Rechecked 2026-11-09 (UTC): Merged ACP R4 terminal budgets and v2 host admission onto v0.5.0 main alongside the security audit remediation. Exact-action authority, environment clearing, owned cleanup, pre-credential v2 admission, authenticated CLI serving, and workspace containment hold unchanged.

Rechecked 2026-11-07 (UTC): Reconciled ACP R4 with current main: exact-action authority, environment clearing, owned cleanup and pre-credential v2 host admission remain enforced. Terminal expiry is recoverable only after confirmed cleanup. The public compatibility-probe constructor still refuses released worker profiles.

Rechecked 2026-11-07 against the security audit fixes: ordinary CLI reads are authenticated, development origins require explicit opt-in, and dashboard overrides cannot follow asset symlinks. Workspace setup and data hooks inherit the resolved worker containment policy; unsupported containment fails closed. No event schema, primary-checkout isolation, mission push, or delivery invariant changes.

Rechecked 2026-11-02 (UTC) against the signal intake pipeline: `.kranz/signals/` is both read-denied and write-denied across sandboxed sessions and permission profiles, its append-only ledger uses domain-separated HMAC sealing (`kranz.signal-ledger.v1`) and an out-of-repo high-water mark, and `/api/hooks/sentry` joins `/api/hooks/github` as an independently HMAC-authenticated webhook route that creates only undrafted `signal-proposal: unconsented` tickets. All documented invariants hold unchanged.

Rechecked 2026-10-22 (UTC) against P2/P3 engine hardening and contract read-back: read-back sessions run in an isolated scratch directory with all file/shell/search tools disabled and receive only `command` and `checkerFiles`. All documented invariants hold unchanged.

Rechecked 2026-10-18 (UTC) against the security and correctness hardening sweep: Git tag/config/network guards, sandbox authority masks, validator snapshot nofollow checks, and credential scrubbing were tightened. All documented invariants hold unchanged.

Rechecked 2026-10-12 (UTC): R4 keeps exact one-use terminal authority and owned-namespace execution. Capacity is reserved before consent; controls have separate bounded accounting. Command/retention expiry is recoverable only with confirmed cleanup. Production terminal capability and the qualified 600-second v2 session ceiling stay unchanged.

Rechecked 2026-10-11 (UTC) against the hosted stack headroom change: stream read buffers moved to the heap and large stage futures are boxed where they are awaited. Memory placement only; no stage, gate, permission or invariant behavior changed.

Rechecked 2026-10-06 (UTC): R3 measurement profiles exist only in test builds. Production v2 remains refused; live measurements require a separately approved, one-attempt manifest. Kernel accounting remains on the protected supervisor channel.

Rechecked 2026-10-06 (UTC) against ACP resource failures (R2). The test-only
resource revision adds bounded tmpfs and session-time limits plus protected
supervisor observations. Classification requires observed evidence, not a worker
exit code or configured ceiling alone. The optional completion/state fields are
additive. Namespace removal is recorded separately from private-home cleanup;
engine death can leave a stopped namespace and ledger for explicit recovery.
Production v1 supervision and the existing authority boundaries are unchanged.

Rechecked 2026-10-04 (UTC) against ACP profile resource ceilings (R1); the sandbox container tier still carries `--pids-limit`, and ACP ceilings apply only to revisions that declare them; currently that is a test fixture. Overrides have runtime floors and revision maxima, and production v1 profiles remain unchanged. No invariant changed.

Rechecked 2026-10-04 (UTC): the container fixture helper now matches its
Unix-only test callers. Production containment, authority and deadlines are unchanged.

Rechecked 2026-10-03 (UTC) for the completed container-denial fixture scope.
File and network access probes require guest receipts and confirmed cleanup;
production routing, process ownership and mission contracts are unchanged.

Rechecked 2026-09-30 against the container-denial fixture changes: production
sandbox policy and deadlines are unchanged. File-access denial probes now
require guest execution, the expected access failure and confirmed cleanup;
local synthetic checks do not substitute for the live Linux receipt.

Rechecked 2026-09-29 (UTC) against the public-documentation addition to AGENTS.md; consent, containment, Git and event-log invariants are unchanged.

## What this is

Rechecked 2026-09-26: Sgian write credentials now require explicit operator
opt-in to an absolute helper outside the checkout and are never issued to
enforced workers. Approval controls render and refuse ambiguous characters;
external acceptance requires committed, covered source. Progress batches use
the existing single writer, and mount admissions re-prove the current image.

Rechecked 2026-09-25 for the shared ACP extraction: framing, bounded readers
and unique-key decoding move to `kranz-acp`. Engine process supervision,
credential filtering and durable permission authority retain their owners.
Broker answers are a local input type and cannot be created by a wire frame.
Released worker profiles keep filesystem, terminal and resume capabilities
disabled. A private terminal fixture now requires exact-action consent and uses
the owned namespace, scoped handles and confirmed descendant cleanup. It adds
no host execution fallback or production configuration switch. See the
[terminal contract](../../scoping/acp-terminal-provider.md).

Rechecked 2026-09-22 for the Sgian release corrections: coordination helpers use
bounded process-tree supervision and a cleared discovery environment. Worker
credential guards cover dropped futures; the scrubber recognizes client tokens.
These reinforce existing process and evidence boundaries without granting any
new mission authority. Unconfirmed revocation still needs operator action.

The load-bearing invariants a change in kranz must never break, each with WHY
and where it is enforced. These are not style preferences; several have a scar
behind them (named incidents, respawns, a shipped-broken push). Break one and
you can corrupt a mission log, ship an empty deliverable, or push to a remote
kranz is never supposed to touch. If a change seems to require violating one,
that is a `contractChangeRequest`, not an edit.

## kranz never pushes (local default)

On a local host the engine only writes the working tree and **local** refs: it
advances the mission branch, tags milestones, and merges `--no-ff` into the base
branch locally. It never contacts a remote. The human runs `git push`.
WHY: git is the source of truth (plan §4.4) and a machine that can push can
ship unreviewed work; a piped gate once masked a build failure and shipped a
broken push (AGENTS.md rule 2, rule 4).

The **sole** exception is the explicit, ref-restricted `kranz exec --push
<REMOTE>` cloud handoff. [exec.rs](../../../crates/cli/src/exec.rs)
requires a completed mission and a branch tip matching the validated commit
in the checked event log. It scans all commits since the pinned base, including
messages and changes later reverted. [git_ops.rs](../../../crates/engine/src/git_ops.rs)
`push_mission_branch_at` checks the tip again and builds a single non-forcing
refspec from that exact object ID to the named `kranz/*` branch. It rejects
caller-supplied refspecs, flags, whitespace and branches outside that namespace.
The remote must also be a plain, already-configured
name; flag-shaped values and arbitrary URLs cannot become Git options. The handle it runs on is hardened like every other
(below), so the tree the worker just wrote cannot answer the push with a
`pre-push` hook or a planted `core.sshCommand`.
[merge.rs](../../../crates/engine/src/merge.rs) states
in its module doc that the gated merge never calls push — the base branch is
only ever advanced locally.

## base_sha is pinned at approval and never re-resolved

At plan approval `approve_plan` resolves the base branch tip exactly once
(`self.repo.rev_parse(&base)`) and records it on the `plan.approved` event; it
lands on `mission.base_sha` and is exported to worker/validator sessions as
`KRANZ_BASE_SHA`. Mission deliverable diffs use the pinned sha, never a replacement resolved
from the moving branch name. The external approval driver re-reads the branch
only to detect drift and refuse consumption; it does not replace the pin. Merge
separately binds its scratch integration to the live base it will advance.
WHY: incident m-660ffc — a contract's `git diff main` assertion raced a commit
landing on the base branch mid-mission (design.md deviation 6). Re-resolving the
base anywhere after approval reintroduces that race.

## Approved reviewer independence survives fallback

An enabled `reviewerIndependence` role must retain a known different model family
from every recorded worker attempt. The approved plan owns this policy; live
config and plan revisions cannot relax it. Each resolved reviewer, retry and
confirmation is checked before launch; unknown identity, same-family fallback
or a skipped required role blocks the milestone. Closure also requires a
successful compatible review from the latest relevant validation round: neither
a skip nor a replayed completion status substitutes for that evidence. Final
gates and lesson preparation must preserve the reviewed checkout; detected drift
starts a fresh validation epoch and blocks. Containment remains a separate
requirement. [Implementation](../../../crates/engine/src/reviewer_independence.rs);
[configuration](../../config-composition.md#reviewer-independence-reviewerindependence).

## The event log is append-only, single-writer, redact-at-write, sealed

One engine process owns `events.jsonl` at a time via a lock file
([event_log.rs](../../../crates/engine/src/event_log.rs) `EventLog::acquire`).
Seq starts at 1 and increases by exactly 1 — any gap/duplicate is
`LogCorruption`; the append handle is opened `append(true)`; a torn final line
from a crash is repaired before the next append. Every payload is scrubbed on
the way in: `append_redacting` runs `scrub::scrub_json_value` and emits a
`secret.redacted` audit event immediately after any redaction (fingerprints
only, never values).
WHY: two writers on one log corrupt it, so the liveness probe carries a hard
rule — **anything uncertain must NEVER report Dead** (a false Dead lets two
engines write one log). Stealing a provably-live lock needs
`--dangerously-steal-live-lock` (design.md "Cross-process control").

Since the 2026-09-01 adversarial audit the log is also **sealed**. Every line a
keyed writer produces carries `h` (a sha256 chain over the previous `h` and the
event's canonical bytes) and `m` (an HMAC of `h` under the repository authority
key); `parse_log_bytes` verifies both, so every reader inherits the check.
New seals carry `v:2` and bind that version through the
`kranz.event-log.v2\n` hash prefix. They use exact float parsing and sorted
object keys. Versionless seals retain the legacy parser and hash format;
never relax a failed hash or re-sign old evidence to make an upgrade pass.
Unsealed lines are refused at or above the mission's out-of-repo seal floor,
integrity may never be dropped mid-log, and `resume` refuses a log that ends
below the recorded high-water mark. WHY: three gate decisions read the log back
mid-run, so a forged append or a rollback by truncation is a live consent
bypass, not only an audit gap. The orchestrator re-seed and the mission
report likewise take the approved plan from the latest `plan.approved`/
`plan.revised` event in this sealed log, not from `plan.json` on disk; a
differing on-disk file is reported as a decision and ignored.

Queued operator messages (`user.message`, plus answers recorded by
`question.answered`) wait in `pending_user_messages` until an
`orchestrator.decision` folds them. That fold removes queued messages only
per the decision's optional `consumedUserMessages` field: an engine-written
decision carries `Some(0)` and leaves the queue untouched, and only the
consult turn (`consult_user_messages`) and the blocked-milestone turn
(`handle_blocked`) consume exactly the messages their prompt showed — a
message that arrives mid-turn survives it. A legacy event written before
the field existed has `None`, and folding it still clears the whole queue,
so old logs replay exactly as before.
([reducer.rs](../../../crates/engine/src/reducer.rs),
[events.rs](../../../crates/engine/src/events.rs))

## The consent substrate is authenticated, and its key lives outside the repo

Human review packets observe existing authority; they never issue consent or
replace a gate. Their HTTP views require a header capability even on otherwise
anonymous loopback servers and are generated in memory, outside validator
inputs and committed reports. Existing controls recheck the exact request and
binding when the operator acts. [Review packet boundary](../../review-packets.md).

The control inbox (`.kranz/missions/<id>/control/*.json`) carries operator
consent: grant approvals, revision decisions, answers, config changes. Every
file therefore carries a `sig` HMAC over the mission id and the command's
canonical JSON ([control.rs](../../../crates/engine/src/control.rs)); `drain`
and `peek_interrupt` verify it in constant time and quarantine anything
unsigned or wrongly signed to `.bad` without applying it. The key that signs
control files and MACs the log is per-repository and lives OUTSIDE the
repository, under the global kranz dir (`$KRANZ_HOME`, else `~/.kranz`), at
`keys/<repo fingerprint>.key`, mode `0600` in a `0700` dir
([paths.rs](../../../crates/engine/src/paths.rs)). Seal floors and high-water
marks sit beside it.
WHY: it was a plain directory any process with repo write access could drop a
file into, which made forging a human approval a one-file operation for a
worker, a validator, or any gate command (the 2026-09-01 adversarial audit,
C1). Never move this key inside the repo, and never widen the sandbox denies
that cover its directory. A key an agent can read or replace proves nothing.

## Engine-side git is hardened by default

`GitRepo::open` ([git_ops.rs](../../../crates/engine/src/git_ops.rs)) returns a
handle that neutralizes executable git configuration (hooks, `core.fsmonitor`,
filter drivers, custom merge drivers, `gpg.program`) and ignores user and
system config scope for local operations. Engine diffs also disable external
diff programs and text converters. Local Git runs with a cleared, allowlisted
environment. Every invocation rechecks the original driver boundary, retaining
its overrides across clones and driver removal while refusing new driver names
and repository ordinary/conditional includes. Enforced sessions and gates
protect configuration files, Git indirection and metadata directory nodes;
unprotectable writable layouts fail closed. Unsandboxed host writers can still
race a preflight read. Explicit network operations retain their separately
guarded operator credential path. Every Git subprocess has a deadline and
separate raw stdout/stderr limits; overflow is an error, never a successful
truncated result. See [Git execution boundary](../../git-execution-boundary.md).
`open_unhardened` is the explicit escape hatch, with no engine caller, and
`ensure_identity` pins the operator's resolved `user.name`/`user.email` into
local scope so hardened invocations do not restamp commits.
WHY: engine-side git runs in the tree the worker controls, at the integration
worktree handle, the per-feature checkpoint commit, and the push. An unhardened
handle would execute a planted `pre-commit` or `core.sshCommand` outside every
sandbox with the engine's full ambient environment. Hardening was previously
opt-in at a handful of sites; the sites that forgot were the hole (the
2026-09-01 adversarial audit, H3). Invert this back and the hole returns.

## A mission must deliver (empty-deliverable gate)

Before any contract assertion, `final_gate`
([finalization.rs](../../../crates/engine/src/orchestrator/finalization.rs)) runs two checks,
in order: it counts non-meta commits in `base_sha..HEAD`, failing the mission
if that count is 0, then (if commits exist) diffs the two trees directly and
fails the mission if that net diff, once mission-record paths
(`contract_sweep::is_mission_record_path`) are excluded, is also empty — a
commit immediately reverted, or an `--allow-empty` commit, both land a
non-meta commit while changing nothing. Either check terminates the mission
`Failed` with an explicit reason, and a green contract can never override
them — both run first. Both checks use the same captured commit. Final gates
and lesson preparation must preserve the clean checkout even without a
reviewer independence policy. Before sealing, the engine accepts that commit
or a single direct child limited to its report, mission index and recorded
lesson paths. The mission branch must still point at the accepted commit.
WHY: a run that produced nothing must fail honestly,
never COMPLETE on an empty diff (AGENTS.md rule 8). Do not defeat this gate.

## Worktree isolation: the primary checkout stays byte-untouched

In worktree mode, mission-branch git ops run in a dedicated integration
worktree (`setup_mission_worktree`/`teardown_mission_worktree`), reached via
`active_repo()`/`active_root()`, never the primary tree. Deliverable twins
(plan.md, revised-plan.md, report.md) are written **untracked** into the primary
runtime dir for operator visibility, never committed there. The out-of-contract
sweep asserts the primary is still on `primary_branch_at_start` and
`is_clean_tracked` — a tracked write into the primary is a finding.
WHY: the primary checkout must survive a mission byte-untouched; never check out
the mission branch in, or commit to, the primary tree from run/approve/validation
(AGENTS.md rule 7).

## Build output reclaim is the one place the engine deletes files without per-action consent

The engine may now delete files — operator-configured build output — without
per-action human consent, via `MissionEngine::reclaim_build_output`
([orchestrator.rs](../../../crates/engine/src/orchestrator.rs)) calling
[`build_output::remove_build_output`](../../../crates/engine/src/build_output.rs).
This widens what the engine may do under operator configuration; no other
invariant changed, and every limit below holds:

- Only entries the operator configured in `buildOutputDirs` are candidates;
  an empty list (the default) disables the feature entirely, and every
  entry is re-validated (relative, no `.`, `..`, empty component, or
  backslash — `/` is the only accepted separator) before removal. Removal
  also refuses an entry whose on-disk spelling (case, Unicode
  normalization, or an 8.3 short name) differs from the configured entry,
  component by component (`SkippedNameMismatch`).
- Only inside the mission's own integration worktree in worktree isolation
  (`MissionEngine::active_tree_is_own_integration_worktree`) — never the primary
  checkout, another mission's worktree, a validator snapshot, or a shared
  cache. Any ambiguity (no active tree, a canonicalize failure, a path that
  happens to equal the primary repo root) resolves to refusing the reclaim.
- Never a symlinked entry or a symlinked parent component, and never
  through a symlink: `remove_build_output` opens each path component
  no-follow and skips rather than follows.
- Never a directory holding git-tracked files (`SkippedTracked`): the count
  (`GitRepo::ls_files_tracked_count`) is literal and case-insensitive over
  the exact path the engine opens, never a glob or pattern. A tracked-file
  check that cannot answer removes nothing and is recorded with its
  reason (`TrackedCheckFailed`), fail closed.
- Only at milestone start or the top of a validation round
  (`begin_milestone`/`validation_round`), with no worker or validator
  session running at that boundary — called at `begin_milestone` (after
  `MilestoneStarted`) and `validation_round` (after `MilestoneValidating`),
  both before `record_disk_footprint`.
- Only when measured free space on the worktree's volume is below
  `diskFloorBytes + buildOutputMarginBytes`; a free-space probe that cannot
  measure (e.g. a non-Unix host) means nothing is removed.
- Always recorded as exactly one `orchestrator.decision`, naming every
  configured directory's outcome and bytes plus the measured free space
  before and after, even when every entry was skipped or absent — so the
  removal attempt is always auditable from the event log.

See `architecture/mission-pipeline.md` and `validation/gates.md` for how
this fits into the milestone-boundary ordering.

## Full-workspace gates, bare exit codes, fmt before done

The regression suite gates the **whole workspace**, never `-p kranz-engine`
alone (a crate-scoped pass hides breakage in consumers). Read a gate's raw exit
code — never pipe it (`... | tail -1` once masked a failure). Run
`cargo fmt --all` before finishing; CI gates `cargo fmt --check`. The gated-merge
runner [merge_gate.rs](../../../crates/engine/src/merge_gate.rs) encodes the same
suite in order — `cargo fmt --all --check`, `cargo clippy --workspace
--all-targets -- -D warnings`, `cargo test --workspace`, plus six
`apps/dashboard` gates (including an embedded-bundle freshness check) only when
the dashboard is touched — and stops at the first failure with the base branch
untouched (AGENTS.md rules 1–3).

## Related standing rules

- **Contract files are additive-only**: `events.rs`/`types.rs` add fields with
  `#[serde(default)]`; never break old logs/configs (AGENTS.md rule 6). This is
  why `base_sha` is `Option` (types.rs).
- **Sandbox fails closed**: a requested `enforce` the platform cannot honor
  refuses to run rather than run unsandboxed;
  [sandbox.rs](../../../crates/engine/src/sandbox.rs) limits `fs+net` TCP
  on macOS to the port bound by the session's filtering egress proxy
  ([egress_proxy.rs](../../../crates/engine/src/egress_proxy.rs)). Engine
  gates without a proxy stay offline. Linux bubblewrap uses `--unshare-net`
  because it cannot reach the host proxy. A proxy that cannot start fails the run
  before the session spawns. The container provider extends the same rule to
  the mounts themselves: a runtime that accepts a bind mount and shares
  nothing would leave the declared write set silently absent, so a host
  without a continuous CI receipt must pass a bind-mount round trip before
  either a session or a gate resolves
  ([sandbox_container.rs](../../../crates/engine/src/sandbox_container.rs)).
  The preflight must also own its helper and confirm daemon absence: a failed
  exchange or uncertain cleanup never grants admission. Interrupted creation or
  unconfirmed removal retains private recovery intent; a guest deadline bounds
  the running helper after engine death. Required runtime mount proofs currently
  support Docker on Linux/macOS and refuse other runtimes before spawn. Session
  preflight uses the configured image; a missing pinned image is refused without
  pulling. Qualified ACP worker profiles also pin argv, private file credentials
  and startup settings, and require worktree isolation. Their engine-run checks
  stay offline and receive no selected worker login. Contained ACP completion
  requires an observed Docker-client exit status; expiration of its bounded
  wait fails closed, and killing that client cannot establish success. See
  [mount preflight ownership](../../acp-containment.md#mount-preflight-ownership).
  Filtered egress requires a recognized stable Docker daemon >=25.0.5, a DNS
  prerequisite rather than blanket qualification. Read-only caches are readable
  and host-mutable, and default-bridge peers share relay access: the documented
  boundary assumes a trusted host/daemon, not hostile Docker tenants.
- **Authority material is write-denied, not only read-denied**: every path the
  read deny names, plus `<repo>/.kranz`'s engine-owned stores (`queue/`,
  `tickets/`, `lessons/`, `hook-status/`, `signals/`), every SIBLING mission dir, the
  global key and seal dirs, and the session cwd's `.git` config-and-hook
  surface. Seatbelt also seals the direct children of `<repo>/.kranz` and
  `.kranz/missions` and denies the operator's own tty read, write and ioctl;
  bwrap unshares pid, ipc, uts and cgroup and takes `--new-session`
  unconditionally; the container tier carries the relay's `--user`,
  `--cap-drop ALL`, `no-new-privileges` and `--pids-limit`, and mounts only the
  Cargo cache subdirs rather than the credential-bearing `$CARGO_HOME` root.
  Mount-backed sandboxes use private read-only authority directory views,
  preserving allowed policy entries while hiding token/config files created
  or atomically replaced after launch. Seatbelt also pins authority ancestors
  against renames that would move protected files outside their path denies.
  On Linux, restoring a writable private workspace must also restore any Git
  or cache write protections it covers, before deeper authority masks are
  applied. A later host bind must never reopen a protected path or hidden
  credential.
  WHY: under `workerIsolation: "checkout"` the session cwd is the repo root, so
  a contained worker could once overwrite the trust root it could not read, or
  forge approvals into a sibling mission's inbox (the 2026-09-01 adversarial
  audit, H2/H3/H7/H8/H11/H12).

## One-call consent never widens mission policy

An ACP answer names an exact request and binding digest. The engine must persist
the resolution before writing the protocol response; a sent receipt is not proof
of the effect. Prohibited or incomplete actions cannot be approved, and only
unique certified once-only options qualify. Expiry, action drift, a dead peer
or a lost response channel closes the request without retrying the effect.
A deadline belongs to its session, not sibling candidates. Mission-wide controls
still stop and join the batch before they apply; only permission answers and
noninterrupting messages are handled immediately.
Local capability authority is recorded as such; only a verified Slack interaction
supplies a Slack user identity. Permission callbacks alone remain cooperative;
only the explicit qualified worker profiles add the separately proven container
boundary. See [consent operations](../../acp-live-permissions.md) and
[profile admission](../../acp-containment.md#qualified-ordinary-workers).
