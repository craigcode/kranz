---
title: Glossary
owner: mixed
freshness: check-on-touch
last_verified: 2027-01-01
verified_against:
  - crates/engine/src/approval.rs
  - crates/engine/src/build_output.rs
  - crates/engine/src/git_ops.rs
  - crates/engine/src/contract_standard_gates.rs
  - crates/engine/src/command_output.rs
  - crates/engine/src/contract_timeout.rs
  - crates/engine/src/contract_lint.rs
  - crates/engine/src/contract_scope.rs
  - crates/engine/src/events.rs
  - crates/acp/src/lib.rs
  - docs/scoping/shared-acp-client.md
  - crates/engine/src/container_egress.rs
  - crates/engine/src/orchestrator/live_permissions.rs
  - crates/engine/src/acp_worker.rs
  - crates/engine/src/acp_resources.rs
  - crates/engine/src/backend_acp.rs
  - crates/engine/src/reviewer_independence.rs
  - crates/engine/src/types.rs
  - crates/engine/src/orchestrator.rs
  - crates/engine/src/orchestrator/finalization.rs
  - crates/cli/src/exec.rs
  - crates/engine/src/config.rs
  - crates/engine/src/planning.rs
  - crates/engine/src/control.rs
  - crates/engine/src/event_log.rs
  - crates/engine/src/paths.rs
  - crates/slack/src/format.rs
  - AGENTS.md
---

Rechecked 2027-01-01 (UTC) against the audit's Low fixes in `paths.rs` and `crates/slack/src/format.rs`. A seal floor file reading `0` seals from the first seq, and the Slack outcomes card lists plan approvals by source. The terms defined here are unchanged.

Rechecked 2026-12-31 (UTC) against the audit's Medium fixes in `approval.rs`, `config.rs`, `git_ops.rs` and `orchestrator.rs`. `localBackendAllowedHosts` matches IP literals by address and a `baseUrl` with whitespace is refused. The terms defined here are unchanged.

Rechecked 2026-12-31 (UTC) against the pre-release audit fixes. The validated tip is read only from an engine-written record, and a malformed latest record fails the handoff. `localRouteAdmitted` is set by executor routing and is operator-only. The terms defined here are unchanged.

Rechecked 2026-12-29 (UTC) against `approval.rs` and `events.rs`.
The approval source names the route that committed the plan. The actor
class identifies the kind of authority used. Neither establishes whether
a person reviewed the plan. Legacy events can lack both.

Rechecked 2026-12-29 (UTC) against `crates/engine/src/types.rs`,
`crates/engine/src/config.rs` and `crates/engine/src/orchestrator.rs`. The
optional `<role>.localModel` names the model sent to a local endpoint. It is
not an operator-only key; `<role>.baseUrl` still is. The terms defined here
are unchanged.

Rechecked 2026-12-28 (UTC) for 0.7.1. The Git remote checks and event log lock checks use the existing definitions. The glossary is unchanged.

Rechecked 2026-12-27 (UTC) against the Beta 7 security audit remediation across `git_ops.rs`, `event_log.rs`, `paths.rs`, `control.rs`, `config.rs`, `orchestrator.rs`, `finalization.rs`, `container_egress.rs`, and `slack/src/format.rs`. The terminology defined in this note still holds.

Rechecked 2026-12-26 (UTC) against the security audit fixes in this release: macOS gates lose Keychain, Mach registration, IOKit and default pseudo-terminal access (`gatePty` or a `pty-script` contract grants it), every profile denies the clipboard, `runs/pty-transcripts` is session-denied, planning prompts fence repository knowledge and lessons, `workspace.provider` is operator-only, the Slack bridge no longer falls back to a sole healthy repository, and event log appends check the lock holder's token. The statements in this note still hold.

Rechecked 2026-12-26 (UTC) against `crates/engine/src/orchestrator.rs` and
`paths.rs`. Mission record writes refuse linked directories and replace a
linked file. The terms defined here are unchanged.

Rechecked 2026-12-24 (UTC) against `crates/slack/src/format.rs`. The Home
tab escapes ticket titles and permission cards disable emoji conversion. The
terms defined here are unchanged.

Rechecked 2026-12-14 (UTC) against the gate, approval, and hook-status changes.
A grant remains bound to its request. Status signals retain their per-run
capability and have separate blocking capacity. A committed plan notice
does not authorize dispatch. The event and mission terminology is unchanged.

Rechecked 2026-12-13 (UTC). Server cleanup keeps the event log's writer
record in place while closing handles and renaming a mission directory.
The event format and single-writer definition remain unchanged.

Rechecked 2026-12-12 (UTC). The operator file selects build output
directories and sets GitHub webhook authority. Control-inbox commands
cannot change disk limits or waive the worker model floor.

Rechecked 2026-12-12 (UTC) against `event_log.rs`, `git_ops.rs` and
finalization. The glossary now distinguishes the validated tip from the
approval-time base and describes rollback checks on event reads.

Rechecked 2026-12-10 (UTC) against the build-output-dirs hardening in
`build_output.rs`, `config.rs` and `git_ops.rs` (backslash refusal in
validation, an on-disk name-mismatch refusal in removal, and a literal
case-insensitive pathspec for the tracked-file count). No term defined here
changed.

Rechecked 2026-12-08 (UTC) against the build-output reclaim step
(`orchestrator.rs`'s `reclaim_build_output`, which wires the pre-existing
`build_output.rs` into the milestone start and validation boundaries): at
each boundary, when `buildOutputDirs` is configured, the active repo is the
mission's own worktree, and free space is below `diskFloorBytes` plus
`buildOutputMarginBytes`, the engine removes the configured build output and
records one `orchestrator.decision` with each directory's outcome and bytes
plus free space before and after, before the footprint record and floor
check. No term defined here changed. See
`architecture/mission-pipeline.md` and `validation/gates.md`.

Rechecked 2026-12-07 (UTC) against the disk-floor resume change
(`orchestrator.rs`'s `handle_blocked`, `disk_footprint.rs`,
`escalation_metrics.rs`): a milestone blocked with the typed cause
engine/disk is now re-measured and can continue on the next run without
operator guidance once free space is back at or above the `diskFloorBytes`
floor; this is not counted as an operator intervention. No term defined here
changed; this glossary does not define "Blocked". See
`architecture/mission-pipeline.md`.

Rechecked 2026-12-07 (UTC) against the `standardGates` config key
(`types.rs`'s `MissionConfig::standard_gates`, config.rs validation) and the
new approval-only `uncovered-standard-gate` report
(`contract_standard_gates.rs`, new, wired into `orchestrator.rs`'s
`approve_plan`). Nothing this note states changed. See
`docs/notes/contract-standard-gates.md`.

Rechecked 2026-12-06 (UTC) against the milestone-round harness-fault rule: `orchestrator.rs` now blocks a validation round when a due contract command could not start, was rejected by the shell, or fails with the same digest after a fix cycle, and `findings.rs` documents that `command-assertion` findings also come from milestone rounds. `validation/gates.md` describes the rule. Nothing this note states changed.

Rechecked 2026-12-05 (UTC) against the mission disk footprint change: `types.rs` gained the operator-only `diskFloorBytes` setting and the `disk` block cause, and `config::load` applies the 5 GiB default. Nothing this note states changed.

Rechecked 2026-12-04 (UTC): the commit landing this note's changes recorded
at 2026-12-04 UTC (past midnight); nothing further changed.

Rechecked 2026-12-03 (UTC) against the kept-output artefact for failed
contract commands (new `command_output.rs`, `types.rs`, `orchestrator.rs`,
`event_log.rs`, `events.rs`): a non-pass contract `command` assertion now
gets a scrubbed, size-bounded stdout/stderr tail written to
`runs/contract-output/`, named on the engine-written `Finding.commandOutcome`
and on `contract.command.result`'s new `artefactRef`. No term defined here
changed meaning.

Rechecked 2026-11-27 (UTC) against the worker deny-grant change in `orchestrator.rs`: a worker is offered a grant to lift a deny rule only for the command whose denial stopped its session (`RunOutcome.stopping_denied_command`), and otherwise the engine records one decision and the run goes to the normal judgement and respawn budget. Nothing this note states changed.

Rechecked 2026-11-25 (UTC) against the milestone tag change (`milestone_tag.rs`, `git_ops.rs`, `orchestrator.rs`, `events.rs`): a milestone completed again after a reopen moves its local `kranz/<mission>/<milestone>` tag to the commit that passed, and `milestone.completed` gained optional `tagCommit`, `retaggedFrom` and `staleTag` fields. No term defined here changed meaning.

Rechecked 2026-11-24 (UTC) against a test-only change in `contract_lint.rs`: the lint timeout summary test gives its second run its own scratch directory, so the copied Windows sleep fixture is not overwritten while still open. No term changed.

Rechecked 2026-11-23 (UTC) against the configurable contract-command timeout
(`contract_timeout.rs`, `contract_lint.rs`, `types.rs`, `orchestrator.rs`,
`config.rs`, `planning.rs`, `contract_scope.rs`): added
`contractCommandTimeoutSecs` to the "Operator-only config keys" entry below;
it joins the `CONFIG_TRUST_RULES`-enforced keys refused from the project
layer and from runtime config-change patches. No other term changed.

Rechecked 2026-11-23 (UTC) against the fix-id change: `findings.rs` picks a fix feature's id cycle as the next free one on the milestone (`next_fix_cycle`), so a repair or a tier escalation no longer reuses an id; `orchestrator.rs` gained comments and tests only. No term changed.

Rechecked 2026-11-22 (UTC) against `contract_scope.rs`: the `#[allow(dead_code)]` lines on `due_index` and `is_due` are removed, since the validation round calls both. No term changed.

Rechecked 2026-11-21 (UTC) against the worker `git stash` deny: `docs/design.md` lists `Bash(git stash*)` in the worker deny set and says how each backend matches a deny rule on a compound command line; `backend_acp.rs` and `backend_acp/terminals.rs` gained tests only. No term changed.

Rechecked 2026-11-19 (UTC) against `contract_scope.rs`, `orchestrator.rs`,
`planning.rs` and `types.rs`: added the "Not-yet-due assertion" entry below.
No existing term changed.

Rechecked 2026-11-18 (UTC) against `AGENTS.md`'s Even G2 command line now runs `scripts/check-npm-audit.py` in place of `npm audit --audit-level=high`. No term changed.

Rechecked 2026-11-17 (UTC) against the grant wait and stall record in `types.rs` and `orchestrator.rs`. A respawn still re-runs a failed worker; the first run per feature that ends with its command moved to the background is not counted against `maxRespawns`. No term changed.

Rechecked 2026-11-17 (UTC) against the temp-directory cleanup in `orchestrator.rs` and `event_log.rs`: the worker-auth preflight home is removed once its verdict is known, abandoning a mission removes its worktrees that hold only committed files, and `EventLog` can report that its acquire took an existing lock over. No term changed.

Rechecked 2026-11-16 (UTC) against the Windows lock probe in `event_log.rs`. No term changed.

Rechecked 2026-11-15 (UTC) against a test-only change in `control.rs` and `container_egress.rs`: two unit tests no longer depend on the scratch directory sitting outside a mission directory, so they pass under the contract gate's `TMPDIR`. No behaviour described here changed.

Rechecked 2026-11-14 (UTC) against the grant decision binding fixes: a pending grant request carries `requestSeq`, and Slack grant buttons carry the request's sequence number and kind. No term changed.

Rechecked 2026-11-13 (UTC) against the signal intake config change: `signals.sentry.apiBaseUrl`, `signals.sentry.tokenEnv` and `signals.sentry.allowedHosts` joined the operator-only keys, and `signals.sentry.secret` stays settable per repository. No term changed.

Rechecked 2026-11-12 (UTC) against the Sgian mission-runner terminal wiring: `AcpBackend::for_mission_worker` enables `SgianTerminalProvider` for uncontained checkout ACP workers when configured; released ACP profiles, role boundaries and mission lifecycle terms remain unchanged.

Rechecked 2026-11-11 (UTC) against the write-path notices: Slack plan cards state when a plan declares no write paths. No term changed.

Rechecked 2026-11-11 (UTC) against the second audit round: the project layer may lower `hooks.ciDraftsPerHour` and never raise it. No term changed meaning.

Rechecked 2026-11-11 (UTC) against the evidence fixes in the orchestrator (fenced contract-command output, the pty final-gate check). No term changed.

Rechecked 2026-11-11 (UTC) against the orchestrator backend rule: the project layer may set `orchestrator.backend` only to `claude`; the operator-only entry says so. No other term changed.

Rechecked 2026-11-11 (UTC) against the ticket-queue binding: the Slack todo Queue target now carries a mission id alongside the slug. No glossary term changed meaning.

Rechecked 2026-11-11 (UTC) against the consent-binding fixes: webhook queueing now needs the operator-only `hooks.autoQueue` key, documented in `docs/protocol.md`. No term changed.

Rechecked 2026-11-11 (UTC) against the scratch-removal and reaper fixes: ACP private-home cleanup now walks by directory descriptor. No term changed.

Rechecked 2026-11-10 (UTC) against the plan-consent and branch-resolution fixes: plan review surfaces now list the plan's command grants and touch set. No term changed.

Rechecked 2026-11-10 (UTC): Added opt-in `SgianTerminalProvider` behind `AcpBackend::with_sgian_terminals` for uncontained host ACP sessions; released ACP worker profiles keep terminal capability disabled, and mission lifecycle and role vocabulary remain unchanged.

Rechecked 2026-11-09 (UTC): Merged ACP R4 terminal-budget vocabulary and v2 admission notes onto v0.5.0 main; role boundaries and mission lifecycle terms remain unchanged.

Rechecked 2026-11-07 (UTC): Reconciled the typed terminal-budget vocabulary with upstream pane observation types. A read-only pane binding conveys no execution authority, and resource/terminal implementation does not establish R5 qualification.

Rechecked 2026-11-07 against the AGENTS.md reference extraction and security invariant update. The containment guidance moved to its own knowledge note; vocabulary and lesson capture rules are unchanged.

Rechecked 2026-11-02 (UTC) against the signal intake pipeline: undrafted `signal-proposal: unconsented` tickets and Slack `SignalProposalReady` cards extend intake and human consent without changing existing role or mission lifecycle vocabulary.

Rechecked 2026-10-22 (UTC) against P2/P3 engine hardening and contract read-back; no vocabulary or role boundary changed.

Rechecked 2026-10-18 (UTC) against the security and correctness hardening sweep; no vocabulary or role boundary changed.

Rechecked 2026-10-12 (UTC): R4 adds named terminal-budget errors and separates consent accounting from terminal controls. The synthetic provider retains exact authority and contained execution; released profiles keep terminal capability disabled. V2 worker admission remains limited to the previously qualified host and fixed resources.

Rechecked 2026-10-11 (UTC) against the hosted stack headroom change: stream read buffers moved to the heap and large stage futures are boxed where they are awaited. Memory placement only; no stage, gate, permission or invariant behavior changed.

Rechecked 2026-10-06 (UTC): R3 preparation adds optional kernel usage to resource evidence: memory charge high-water mark (not RSS), task high-water mark (including threads), CPU interval and effective limits. Missing values are not zero.

Rechecked 2026-10-06 (UTC) against ACP resource failures (R2). The glossary
now distinguishes configured resource ceilings from observed failure evidence.
Production profile availability, role ownership and permission authority remain
unchanged.

Rechecked 2026-10-04 (UTC) against ACP profile resource ceilings (R1); the ACP worker profile entry now notes revision ceilings and bounded overrides.

Rechecked 2026-10-03 (UTC) for the completed container-denial fixture scope.
File and network access probes require guest receipts and confirmed cleanup;
production routing, process ownership and mission contracts are unchanged.

Rechecked 2026-09-29 (UTC) against the public-documentation rule in AGENTS.md; runtime types, ticket lifecycle and role terminology are unchanged.

Rechecked 2026-09-26 against the approval and evidence remediation. One-call consent still binds the original action; ambiguous display controls now forbid an allow decision. No vocabulary or role boundary changed.

# Glossary

- **Shared ACP client** — `kranz-acp` owns bounded framing and session protocol; the engine retains permission authority, event/cost normalization and process containment. Released profiles keep terminal/filesystem services and resume disabled; a private contained terminal fixture proves the five-operation contract. See [the boundary](../scoping/shared-acp-client.md).

Project vocabulary. Terms link to the note that explains them in depth.

- **Mission** — one unit of work driven through the
  [pipeline](architecture/mission-pipeline.md): draft → review plan → queue →
  run → deliver → gated merge → land. Identified `m-<hex>`.
- **Ticket** — a backlog item at `.kranz/tickets/<slug>.md`. Its additive
  `state:` frontmatter is lifecycle authority; the gitignored `.status`
  sidecar is a write-through compatibility cache. The ticket is planning input
  for a mission.
- **Plan** — the approved unit of intent: `plan.json` (durable, structured) plus
  a `plan.md` twin, committed on the mission branch. Contains milestones,
  features, and the validation contract.
- **Milestone / Feature** — plan structure. A milestone groups features; a
  worker implements one feature at a time.
- **Validation contract** — per-plan assertions the mission must satisfy. Each
  is a `Command` (a build/test/lint invocation), `AgentJudgement`
  (a validator/orchestrator verdict), or `PtyScript` (an interactive terminal check). See
  [gates](validation/gates.md).
- **Not-yet-due assertion** — a `command`/`pty_script` assertion whose
  `milestone` names a plan milestone later than the one currently
  validating. It still runs every round, but its result and any finding
  citing it are recorded record-only (`validation.assertion.notdue` /
  `validation.finding.notdue`) instead of blocking. The final gate runs it
  regardless of due-ness. See
  [milestone-scoped assertions](validation/gates.md#milestone-scoped-assertions).
- **Baseline/candidate pair** — opt-in advisory observations at two actual
  revisions, with approved expectations, separately identified checker overlay
  and source/environment configuration bindings. A recorded pair is not a
  current gate decision. See [critical assertion controls](../contract-controls.md).
- **Orchestrator** — the planning-and-judging agent role: drafts plans, proposes
  revisions, and renders final-gate verdicts. Claude uses a streaming session;
  non-Claude backends use fresh single-shot turns. Execution turns receive the
  current durable-state digest, including the effective repair allowance.
- **Worker** — the coding agent role; one run per feature, using the configured
  checkout or dedicated [worktree isolation](decisions/inviolable-invariants.md).
- **Validator** — the checking roles: **scrutiny** (adversarial review) and
  **functional** (runs the contract's command gates). Configurable floors apply
  to autonomous runs.
- **Reviewer independence** — optional approval-pinned requirement that a reviewer
  use a known model family different from every recorded worker attempt; backend
  fallback, retries and restart must preserve it. Completion requires successful
  compatible review evidence from the latest relevant validation round. See
  [config composition](../config-composition.md#reviewer-independence-reviewerindependence).
- **base_sha** — the base branch tip pinned at approval. All contract/final-gate
  diffs are taken against it; it is never re-resolved later.
- **Validated tip** — the mission branch commit the engine records just before
  completion, after checking the candidate and any permitted report commit.
  The explicit cloud handoff requires the branch to match this commit.
- **Plan identity** — the full sha256 over a plan's canonical JSON, shared by
  dashboard previews and Slack cards. Approval submits the displayed identity,
  so a stale preview cannot commit a replacement plan. The shared implementation
  is `planning::plan_identity`; missing or stale preview identities require a
  refreshed review. See
  [slack-commands](surfaces/slack-commands.md).
- **Event log** — `events.jsonl`, the append-only single-writer source of truth.
  `fold(events)` == `MissionState`; `state.json` is only a cache. Every line a
  keyed writer produces carries `h` (a sha256 chain over the previous `h` and
  the event's canonical bytes) and `m` (an HMAC of `h` under the authority
  key). Checked readers compare the log's last sequence number with the
  snapshot and external high-water mark to detect rollback.
- **Authority key** — a per-repository 32-byte key kept OUTSIDE the repo, at
  `<global kranz dir>/keys/<repo fingerprint>.key`. It signs control files and
  MACs event-log lines. The sandbox denies sessions both read and write of the
  key directory, so an agent can neither compute nor replace a signature.
- **Global kranz dir** — `$KRANZ_HOME` when set, else `~/.kranz`
  (`%USERPROFILE%\.kranz`). Holds the operator config layer plus the authority
  keys, seal floors, and high-water marks. Read from the engine's own
  environment; agent sessions spawn env-cleared and cannot redirect it.
- **Seal floor / high-water mark** — the two out-of-repo witnesses recorded
  beside the authority key. The seal floor is the first `events.jsonl` seq that
  must carry `h` and `m`, so stripping integrity off every line is a forgery
  rather than a legacy log. The high-water mark is the highest seq durably
  written, so truncating the log is caught at resume.
- **Control inbox** — `.kranz/missions/<id>/control/*.json`, the filesystem
  channel the run loop drains for grant approvals, revision decisions, answers,
  and config changes. Every file carries a `sig` HMAC under the authority key;
  unsigned or wrongly signed files are quarantined to `.bad` and never applied.
- **Operator-only config keys** — keys the project layer
  (`<repo>/.kranz/config.json`) may not set because each names a program the
  engine runs, an endpoint it talks to outside the sandbox, a credential, or a
  containment escape: `claudeBinary`, `packDir`, `contractEnvPassthrough`,
  `slack`, `hookStatus`, `<role>.baseUrl`, `<role>.acpProfile`, the `<role>.sandbox.*` widening
  keys, the `dangerouslyAllowAll` family, and `contractCommandTimeoutSecs`
  (the wall-clock limit an engine-run contract `command` assertion gets when
  it carries no `timeoutSecs` of its own). They are settable from the global
  layer only. A repository may RAISE `sandbox.enforce`, never lower it, and
  may set `orchestrator.backend` only to `claude`, since orchestrator sessions
  run at the primary checkout without a sandbox.
  Runtime `config-change` patches carry the same split by source: the
  authenticated control inbox may re-tune bounded mission knobs, while
  consent-bearing keys need an operator surface.
- **Deliver vs Land** — a mission is **Delivered** when it Completes but its
  branch is unmerged, and **Landed** once merged.
- **Drain** — running the per-repo execution queue (`kranz work`); serialized
  per repo.
- **Gate** — a typed check that can be deterministic or model-judged. The
  existing `Gate` interface reports pass/fail; the external protocol separates
  evaluation, engine disposition and operator consent. See
  [gates](validation/gates.md).
- **Empty-deliverable net** — a mission with zero non-meta feature commits vs
  its pinned `base_sha` FAILs rather than falsely Completing.
- **Anti-vacuity** — the contract rule that a filtered test run matching zero
  tests is a vacuous pass, not a real one
  (`grep -qE 'test result: ok\. [1-9]'`).
- **Lessons** — append-only cross-mission memory in `.kranz/lessons/`, injected
  tightly-capped into planning. See [lessons.md](lessons.md).
- **Backend** — the dispatch target a role runs on: `claude`, `codex`, `droid`,
  `kimi`, `cursor`, an OpenAI-compatible `local` endpoint, or a worker-only
  `acp` agent executable. Selection and sandbox support are validated per role.
- **ACP worker profile** — operator-selected `worker.acpProfile` fixing a
  qualified adapter/image, private file credential, startup policy and configured
  egress. It requires contained worktree workers; generic ACP enforcement remains
  refused. Mission egress grants cannot widen its fixed allowlist. Cache and
  relay access assume a trusted host/daemon; a version prerequisite alone is
  not profile qualification. A revision may declare resource ceilings;
  `acpProfile.resources` overrides stay within them. V2 fixes each tmpfs
  and total session time to the selected values, admitting only the reviewed
  macOS/Colima tuple; broader hosts and override ranges remain unqualified. See [profile setup](../acp-containment.md#qualified-ordinary-workers).
- **Resource evidence** — optional `resourceEvidence` on worker completion and
  folded runs: namespace identity, effective ceilings, observation interval,
  protected supervisor counters, matched Docker state and cleanup confirmation.
  A configured ceiling or worker exit code alone is not proof of its cause.
  See [resource scope](../scoping/acp-resource-budgets.md).
- **Mutation authority** — a validated, nonempty token required by the server's
  mutation-capable constructors. Convenience routers mint an undisclosed token,
  so reads work and unauthenticated mutations are refused.
- **`kranz serve`** — the REST/WS mission host. It defaults to loopback and can
  compose an operator-configured catalog of repositories for the dashboard and
  the single Slack bridge.
- **Respawn / fix-cycle / fix-feature** — a respawn re-runs a failed worker; a
  fix-cycle is counted when a validation round emits repair features; a
  fix-feature is a feature created to resolve a finding. Waiving findings
  does not consume a repair round.

- **One-call permission** — a short-lived ACP request bound to one action, offered
  options, peer/session/run, workspace and approved plan/policy. Its durable
  resolution precedes the response; delivery and tool outcome remain separate.
  Expiry ends the affected session without cancelling sibling candidates.
  It never becomes a mission-wide command grant. See
  [live consent](../acp-live-permissions.md).
