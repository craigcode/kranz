---
title: Positioning — kranz is a governance and evidence layer
owner: operator
freshness: check-on-touch
last_verified: 2027-01-01
verified_against:
  - crates/acp/src/lib.rs
  - docs/scoping/shared-acp-client.md
  - docs/roadmap.md
  - docs/scoping/governance-evidence-layer.md
  - docs/scoping/flight-rules-engineering-standards.md
  - crates/engine/src/backend.rs
  - crates/engine/src/outcomes.rs
  - crates/engine/src/trace_export.rs
  - crates/cli/src/ready.rs
---

Rechecked 2027-01-01 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`, against `crates/engine/src/outcomes.rs`. The per-mission approval source is held as an `Option` instead of a list; the counts are the same. The positioning decision and freeze in this note are unchanged.

Rechecked 2026-12-31 (UTC) against `crates/engine/src/outcomes.rs`. Outcomes count one approval source per mission, from the first `plan.approved`. This is evidence reporting; no positioning boundary moved.

Rechecked 2026-12-29 (UTC) against the Beta 8 roadmap, `outcomes.rs` and
`trace_export.rs`. Outcomes count approval sources separately from grant
latency. Trace export changed only in test fixtures. The unsigned evidence
export and approval attribution leave the positioning decision and
execution freeze unchanged.

Rechecked 2026-12-28 (UTC) for 0.7.1. The roadmap proposes an evidence export and two design decisions for Beta 8. It adds no execution or prompt-optimization capability. The positioning decision and freeze are unchanged.

Rechecked 2026-12-27 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`, against `crates/cli/src/ready.rs` (`.kranz/serve.addr` added to runtime gitignore sentinels). The positioning decision and freeze in this note are unchanged.

Rechecked 2026-12-26 (UTC) against the security audit fixes in this release: macOS gates lose Keychain, Mach registration, IOKit and default pseudo-terminal access (`gatePty` or a `pty-script` contract grants it), every profile denies the clipboard, `runs/pty-transcripts` is session-denied, planning prompts fence repository knowledge and lessons, `workspace.provider` is operator-only, the Slack bridge no longer falls back to a sole healthy repository, and event log appends check the lock holder's token. The statements in this note still hold.

Rechecked 2026-12-24 (UTC) against `crates/engine/src/outcomes.rs`. Ratio
fields changed from a closure to an eager value for a compiler lint. The
decision is unchanged.

Rechecked 2026-12-12 (UTC) against `backend.rs`. The `AgentEvent` comment
now explains that additional blocks can refer to the preceding raw frame.
The execution freeze and the evidence boundary are unchanged.

Rechecked 2026-11-25 (UTC) against `trace_export.rs`: its test fixtures gained the three new optional `milestone.completed` tag fields, set to none. Trace export behaviour is unchanged and no positioning boundary moved.

Rechecked 2026-11-24 (UTC) against the lesson check record and listing
(`crates/engine/src/lesson_checks.rs`, `kranz lessons list`): both are
read-only evidence/record surfaces. The only new model-facing text is the
capture-turn `CHECK:` question; no prompt-injection, lint-generation or
execution primitive is added. The freeze and the retained surfaces are
unchanged.

Rechecked 2026-11-24 (UTC) against `outcomes.rs`: `Outcomes` gained an `abandoned` field that reports abandoned missions beside the autonomy ratio without feeding it. This is evidence reporting; no positioning boundary moved.

Rechecked 2026-11-16 (UTC) against the `ready.rs` change: `kranz ready` lists a missing Windows sandbox host preparation as a host blocker outside the score. It is a readiness report, not an execution primitive. The freeze and the retained surfaces are unchanged.

Rechecked 2026-11-02 (UTC) against the signal intake pipeline (`docs/scoping/signal-intake.md`): verified external signals land in a sealed evidence ledger, deterministic triage proposes nonced-fenced `signal-proposal: unconsented` tickets behind explicit human consent, and `outcomes` reports read-only `signalConsentLatency`. No autonomous execution, code-generation, or prompt-optimization primitive is added.

Rechecked 2026-10-06 (UTC): R3 preparation measures external adapter/toolchain resource use and checks enforcement. Its fixed offline workload is a qualification fixture, not new prompt, routing or code-generation machinery.

Rechecked 2026-10-06 (UTC) against ACP resource failures (R2). The existing
backend seam supplies trusted resource observations to completion events and
folded evidence. Test-only resource limits bound external execution; they add no
scheduler, retry policy, prompt optimization or code-generation machinery.

Rechecked 2026-10-03 (UTC): the roadmap completes the container-denial test
ticket. Execution, prompt-optimization and skill-capture boundaries are unchanged.

Rechecked 2026-09-29 (UTC) against the roadmap and scoping cleanup; engineering ownership, the execution freeze and retained evidence features are unchanged.

Rechecked 2026-09-26 against the remediation roadmap. Approval integrity, evidence coverage, container recovery and resource qualification strengthen the existing boundary; they add no prompt optimization or code-generation machinery.

Rechecked 2026-09-22 (UTC) against the evidence-stream roadmap and
[review-effort pilot protocol](../../scoping/review-effort-pilot.md).
Packets, baseline/candidate comparisons and outcome reasons remain read-only
evidence surfaces. The pilot records manual review observations; it adds no
execution or skill-capture mechanism.

## What this records

Rechecked 2026-09-25 against the [shared ACP scope](../../scoping/shared-acp-client.md).
Extracting protocol transport preserves the shipped dispatch seam. The contained
terminal fixture adds execution receipts beneath that seam; desk
UI remains in Sgian, and no code-generation pool or prompt optimization is added.

A strategic decision about what kranz is, made 2026-07-29. Work that
contradicts it should be flagged against this ADR, not reconciled quietly.

Rechecked 2026-09-20 (UTC) against the
[ACP/gate integration scope](../../scoping/acp-worker-gate-contract.md) and
[v1 contract](../../gate-evaluation-contract.md).
Its consent, external-check and evidence work uses the shipped dispatch seams;
it adds no code-generation pool, prompt optimizer or cross-feature context reuse.
The v0.3.0 integration completes S5 stage evidence and the bounded S6/S7
acceptance scope. Qualified profiles bind credentials and containment through
the existing dispatch seam. Explicit platform limits, unchanged defaults and
release gates remain; no execution-factory or prompt-optimization primitive is added.

Rechecked 2026-09-16 (UTC) against the
[review/evidence follow-ups](../../roadmap.md#scheduled-follow-up--review-efficiency-and-evidence-2026-09-16).
Review packets, comparable receipts, outcome reporting and a bounded review
pilot extend governance and evidence; they add no code-generation orchestration
or autonomous remediation.

**Kranz is a governance and evidence layer for agent work. It is not an
execution harness. One line: kranz dispatches, gates, records and proves.
It does not write code.**

## Reasoning

- **Execution stays behind the backend seam.** External agent CLIs own
  code generation, their model integrations and session internals. Kranz
  translates their lifecycle and permission events into mission controls.
- **Model hosting and fine-tuning are backend concerns.** Hosted frontier,
  hosted fine-tune and local tiers use the routing seam (KRZ-331).
- **Authorization and evidence need durable records.** The append-only log,
  cost records, consent and escalation events, secret-scan decisions and
  outcome folds let an operator reconstruct why a change passed and who
  or what authorized it.
- **Contract validation addresses observed failures** (KRZ-327). Vacuous
  filters and miswired assertions need deterministic checks with executable
  counterexamples, independent of the coding backend.

## Ownership by layer

| Layer | Owner |
|---|---|
| Writing the code | External agent CLIs (plus heterogeneous peers for decorrelation) |
| Model hosting, routing, fine-tune | Backend providers behind the routing seam |
| Dispatch, gates, escalation, cost, provenance, evidence | **Kranz** |
| Domain knowledge | Packs — private, per-consumer, behind the declared contract (KRZ-313) |

## What kranz will not build (frozen)

New in-harness execution primitives: worker pools beyond the shipped M3
machinery, prompt routing sophistication, context-management features, or
anything else whose purpose is to make an agent write better code. Also
frozen (standing non-goals, restated): terminal replacement, editor/LSP
shells, a general agentic IDE.

**Boundary gloss (2026-07-31):** the freeze covers pools whose claimed
value is code velocity or quality. Heterogeneous dispatch
(`heterogeneous-dispatch-pool.md`, KRZ-303) is NOT such a pool — it is a
retained evidence primitive, provided it keeps three properties: outputs
are candidates for judgement (never auto-merged into a winner), the
claimed value is divergence for scrutiny (never throughput), and the
cost multiplier is explicit in the consent surface. Any future use of an
N-backend fan-out for codegen velocity falls under the freeze.

## What is retained, and why it is not "execution"

- **Worktree isolation and the gated merge** (M3/M7): this is how kranz
  delivers an *audited* diff. It bounds and judges execution; it does not
  perform it.
- **The AgentBackend seam and its implementations**: dispatch requires
  adapters. Adapters translate; they do not orchestrate codegen.
- **Planning and plan approval**: the plan is a consent artifact, not an
  execution feature.
- **Flight Rules engineering standards** (M5.5): deterministic selection,
  consent pinning, gate binding, human exception authority, and policy
  evidence are governance primitives, not context-management work. The generic
  lifecycle/resolver belongs in core; actual house rules and rationale remain
  in packs. Design: `docs/scoping/flight-rules-engineering-standards.md`.
- **Local-inference tier**: a backend behind KRZ-331, kept because routing
  and cost governance need a cheap tier — not because kranz hosts models.

## The IP boundary (load-bearing)

Kranz core is domain-free — no customer names, legacy-platform vocabulary,
or customer schema identifiers anywhere in core, enforced mechanically by
the clean-room lint (KRZ-314). Domain knowledge lives in private packs
consumed through the pack contract (KRZ-313). Test for placement: would this
exist in kranz if that specific consumer did not?

## Consequences

- The ACP worker backend is promoted from stretch to critical path
  (`acp-worker-backend`): if kranz dispatches rather than executes, that
  seam is the product.
- The local-inference workstream folds into the backend-routing abstraction
  (`backend-routing-abstraction`) as implementation slices.
- The evidence spine (`outcomes-report-task-class`,
  `escalation-ledger-export`, `provenance-replay`) is the product surface to
  finish first — most of its substrate already exists. Its export writers are
  held to the same discipline as the rest of the layer:
  `trace_export::write_export_output` backs both `export-traces --out` and
  `export-corpus --out`, pinning the parent chain no-follow, refusing a
  symlinked destination, and landing bytes through a rename, so an operator's
  own export cannot be steered into overwriting a file an agent planted a link
  at (the 2026-09-01 adversarial audit).
- Roadmap tension, named: backend_cursor survives re-framed as a dispatch
  adapter under the routing seam; further M3-style parallel-execution
  investment and execution-side continuous-UX items are deprioritised
  unless they serve the governance surface. Series map and sequencing:
  `docs/scoping/governance-evidence-layer.md`.

## Revisit triggers

- A dispatch target's hook/permission surface becomes too weak to project
  gates onto (would force execution features back in-harness).
- The pack contract proves too weak for a real consumer without
  domain-shaped special cases in core — that is a contract redesign signal,
  never a licence to leak domain knowledge into core.
