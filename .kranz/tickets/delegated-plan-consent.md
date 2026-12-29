---
state: done
state-note: Operator selected D-X1 on 2026-12-29 UTC. See docs/scoping/delegated-plan-consent.md and approval-source-provenance for the implementation.
title: "Delegated plan consent: scope it and record the operator decision"
priority: 2
schedule: once
---

## Decision

The operator chose [D-X1, provenance only](../../docs/scoping/delegated-plan-consent.md)
on 2026-12-29 (UTC). The [implementation ticket](approval-source-provenance.md)
owns `CCR-plan-approval-source`. The separate
[operator-key D-X3 design](../../docs/scoping/operator-key-two-class-design.md)
reserves authorship of any future standing consent for the operator.
This decision enables no standing approval or signing. The original scope
below describes the pre-change baseline.

## Goal

Decide whether kranz should let an operator consent in advance to a bounded
class of plans, and write the design that the decision needs. The output is a
scoping document under `docs/scoping/` with the D-X decision recorded, plus
follow-up tickets for whatever is approved. This ticket ships no engine
behaviour that approves a plan without a human.

## Context

Today a plan is approved in one of three ways, and the log does not tell them
apart cleanly:

- A human approves through the CLI, dashboard or Slack.
  `MissionEngine::approve_plan_as` (`crates/engine/src/orchestrator.rs`) takes
  a `live_permission::Actor`.
- `kranz exec` approves every plan it receives, by design, for headless CI
  (`crates/cli/src/exec.rs`, "Auto-approve"). It calls `approve_plan`, which
  attributes the approval to `Actor::LocalRepositoryAuthority`.
- With the operator-only global key `hooks.autoQueue`, a GitHub label can
  queue a drafted plan (`docs/protocol.md`).

`approve_plan_as` rejects `Actor::Policy` with "policy is not plan consent".
That refusal is deliberate. The `plan.approved` payload in `events.rs`
carries the plan and the base SHA and no approver or approval source.

In practice, operators who run a backlog write standing rules outside kranz,
for example "run any plan estimated under a cost ceiling" or "merge when
every assertion passes". A wrapper script or an agent session then applies
those rules and calls the human approval path. The log records a human-class
approval for a decision no human made at that moment, and `kranz outcomes`
grant-latency and rubber-stamp figures inherit the error. The question for
the operator is whether kranz should record that delegation honestly, and
whether it should enforce it.

What the source already provides, checked 2026-12-27:

- One HMAC-SHA256 repository authority key both seals the event log
  (`event_log.rs`) and authenticates control commands, approvals included
  (`control.rs`). Any process that can seal can also sign an approval, and
  the log cannot show that a person, as opposed to a process holding the
  key, made a decision. No code uses an asymmetric or hardware key.
- Deterministic signals a consent could be bounded by or suspended on already
  exist: the approval-time base-tree run of contract assertions
  (`contract_lint.rs`), the out-of-contract path sweep (`contract_sweep.rs`),
  the validator tamper tripwire and snapshot (`validator_integrity.rs`,
  `validator_snapshot.rs`), approval-pinned reviewer independence
  (`reviewer_independence.rs`), the cost estimate, and mission outcome
  reasons (ticket `mission-outcome-reasons`, done).
- Negative controls (`contract_controls.rs`) are opt-in and advisory.
- Nothing detects a worker weakening or deleting tests as such, and nothing
  holds acceptance checks back from the worker.

Technical prior art to read, for design shape only:

- The ITIL standard change: a pre-authorised, low-risk, repeatable change
  class with a named approver and periodic review.
- AWS permissions boundaries: effective authority is the grant intersected
  with a ceiling, with an explicit deny on editing one's own boundary.
- Attenuation-only capability tokens (Biscuit, UCAN): a delegate can narrow
  authority and never widen it.
- A published proposal for per-class "earned autonomy": start at zero
  automatic approvals, grant per change class after reviewing its record,
  record the policy, the checks and the commit for each use, and pause the
  class on an escaped defect.
- The preprint "Who Approved This?" (arXiv 2610.28683), a single-site case
  study in which approvals submitted by a coding agent through a human's
  account were logged as the human's. Its recommendation is to record
  decision authority separately from account identity.

Rules this work must respect:

- `docs/knowledge/decisions/inviolable-invariants.md`: "One-call consent
  never widens mission policy", the authenticated consent substrate, and the
  pinned base SHA.
- `docs/config-composition.md` surface 7 treats every auto-approve-shaped
  path as a hazard with named compensating controls.
- `docs/scoping/signal-intake.md` reuses the queue join and "never the
  auto-approval".
- The positioning ADR: consent work is governance. Nothing here may exist to
  raise throughput by itself or to make an agent write better code.
- `events.rs` and `types.rs` are additive-only. Any new field needs a
  `contractChangeRequest`, `#[serde(default)]` and old-log fixtures.

## D-X operator decision

- **D-X1, provenance only.** Keep "policy is not plan consent". Record an
  approval source on every plan approval, so that a human decision, a
  `kranz exec` auto-approval and an `autoQueue` label are distinct in the
  log, the provenance chain, the review packet, the evidence bundle and
  `kranz outcomes`. Exec approvals stop counting as human review time. No
  new way to approve.
- **D-X2, standing plan consent.** D-X1, plus an operator-authored standing
  consent that the engine can match a plan against. A match approves the
  plan and records which consent revision did it. Merge stays a human
  action.
- **D-X3, standing plan and merge consent.** D-X2, plus the same mechanism
  for the gated Merge action in `crates/engine/src/merge.rs`.

Ticket author's recommendation, labelled as such: ship D-X1 regardless, since
it corrects the record and changes no authority. Scope D-X2 fully, in two
stages: a shadow mode that records "would have approved" and approves
nothing, then activation for one narrow class. Defer D-X3 until D-X2 has
outcome data.

Sequencing note, also the author's view: D-X2 activation should wait for a
way to tell a human-authored consent from one written by a process that
holds the authority key. That question is scoped in ticket
`operator-key-two-class-design`. Shadow mode does not need it.

## Scoping questions the document must answer (for D-X2 and D-X3)

- **Authorship and custody.** Where does a standing consent live? The
  starting position is under the operator's `~/.kranz`, outside the repo and
  every worktree, denied for read and write in every sandbox profile, and
  never settable from repo config, a mission, Slack or a webhook. State how
  the document proves a child cannot author or widen one, and what
  credential authors one given that the authority key cannot distinguish a
  person from a process.
- **Identity.** Each consent has an id, a revision, a content digest, an
  author, a creation time and an expiry. Revisions are immutable. An edit
  creates a new revision.
- **Schema.** A fixed schema of deterministic predicates over data the engine
  already computes: estimate ceiling, task class, touch-set path prefixes,
  ticket origin, backend and sandbox profile. No general policy language and
  no model-evaluated predicate. A predicate the engine cannot evaluate fails
  closed.
- **Ceiling.** Whether a tool-wide ceiling caps every consent, so that
  effective authority is the consent intersected with the ceiling.
- **Narrow-only changes.** Lowering a limit or revoking takes effect at once.
  Raising a limit or widening a class is a new authoring act.
- **Hard exclusions.** List what a standing consent can never cover. Starting
  list: plans that request command grants or egress grants, plans with
  `skipScrutiny`, plans that need a Flight Rule MUST waiver, plans touching
  gate or policy files such as `.kranz/merge-gates.json`, plans whose ticket
  came from a remote trigger, and plan revisions proposed mid-mission.
- **Limits.** Mandatory expiry, a per-consent use cap and a spend cap over a
  window. State what happens at a cap: the plan waits for a human.
- **Runtime bounds.** The estimate is a prediction. State the hard budget
  that stops a mission approved under a consent, and the post-run check that
  the actual diff stayed inside the consented paths, reusing
  `contract_sweep.rs`.
- **Shadow mode.** What is recorded when a consent would have matched, how
  long shadow mode runs before activation, and what evidence the operator
  reviews before turning it on.
- **Suspension.** Which recorded events suspend a consent class
  automatically: a failed mission, a validator tamper event, an
  out-of-contract write, a blocked merge gate, a later revert of a
  consent-approved change. Resuming is an authoring act by the operator.
- **Revocation.** How the operator revokes, and what happens to a queued
  mission approved under a revoked consent. A running mission keeps its
  approval, because approval pinned the base.
- **Approval-time pinning.** The approval event records consent id, revision
  and digest, the evaluated predicate inputs and the actor class. The
  matched consent is pinned the way Flight Rule revisions are pinned.
- **Actor model.** Whether this is a new `Actor` variant distinct from
  `Policy`, so the existing refusal stays true for engine policy and a
  standing consent cannot be confused with it or with a human decision.
- **Mid-mission behaviour.** A standing consent covers plan approval only.
  Grants, revisions, questions and waivers still reach a human or fail
  closed, as `headless-grant-request-fails-fast` describes for headless runs.
- **Reporting.** `kranz outcomes` reports standing-consent approvals beside
  human approvals, never inside grant-latency or the rubber-stamp count, with
  per-class outcomes so the operator can review a class's record. The review
  packet, evidence bundle and dashboard show which consent approved a
  mission.
- **Periodic review.** Whether a consent needs re-authoring after a period or
  a number of uses, beyond its expiry.
- **Interaction with existing paths.** Whether `kranz exec` keeps its
  unconditional auto-approval, moves under this mechanism, or records itself
  as its own source. Whether `hooks.autoQueue` is restated as a standing
  consent.
- **Threats.** Estimate gaming by a plan that understates cost, touch-set
  drift after approval, a planted consent file, replay of an old revision, a
  process that holds the authority key authoring a consent, and a wrapper
  that still calls the human path. Name the control for each or record it as
  an accepted residual.
- **Prerequisites.** Whether activation should wait for stronger review
  evidence that kranz lacks today, such as worker test-tamper detection and
  held-back acceptance checks. If so, name the tickets.
- **D-X3 only.** What a merge consent may require: mission complete, every
  assertion passing, merge gates green from the base branch, no unresolved
  finding, no waiver, no stale-base flag. State whether any of these may be
  relaxed. Kranz still never pushes.

## Out of scope

Autonomous intake, parallel execution, any push, model-judged approval,
risk scores that reduce mandatory review, changes to grant or waiver
authority, and the operator-key design itself.

## Acceptance hints

- `docs/scoping/delegated-plan-consent.md` exists, answers every question
  above, and records the D-X decision with its date and the operator as
  decider.
- The document lists each invariant it touches in
  `docs/knowledge/decisions/inviolable-invariants.md` and states whether the
  invariant holds unchanged, is restated, or needs an operator-approved
  amendment.
- If D-X1 or wider is chosen, a follow-up ticket for approval-source
  provenance exists with its `contractChangeRequest` named and an old-log
  fixture requirement.
- If D-X2 or D-X3 is chosen, implementation tickets exist for the consent
  store, the matcher in shadow mode, the approval record, suspension, the
  outcomes split and activation, with activation blocked on shadow mode.
  Each has an anti-vacuity test gate in the capture-and-check form from
  AGENTS.md rule 5. No existing test name contains `standing_consent`
  (checked 2026-12-27). Recheck before using it as a filter.
- If the operator chooses none of the options, the document records that and
  the ticket closes with the reason.
- Documentation gates pass. No engine source changes land under this ticket.
