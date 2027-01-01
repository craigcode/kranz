---
title: Skill capture stays outside the harness
owner: operator
freshness: check-on-touch
last_verified: 2027-01-01
verified_against:
  - docs/knowledge/decisions/positioning-governance-evidence-layer.md
  - docs/roadmap.md
  - crates/engine/src/knowledge.rs
  - crates/engine/src/lessons.rs
  - crates/engine/src/judgement.rs
  - .kranz/tickets/m5-skill-capture-positioning-decision.md
  - .kranz/tickets/training-corpus-export.md
---

Rechecked 2027-01-01 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`, against `positioning-governance-evidence-layer.md`, which gained only a dated recheck line about how outcomes hold the approval source. The skill capture boundary in this note is unchanged.

Rechecked 2026-12-31 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`, against `positioning-governance-evidence-layer.md`, which gained only a dated recheck line about approval source counting. The skill capture boundary in this note is unchanged.

Rechecked 2026-12-29 (UTC) against the Beta 8 roadmap and the positioning
note's dated recheck. Approval attribution and the evidence export add no
skill capture or promotion. The decision in this note is unchanged.

Rechecked 2026-12-28 (UTC) for 0.7.1. The proposed Beta 8 roadmap and the positioning note’s recheck add no skill capture or promotion. The skill capture boundary is unchanged.

Rechecked 2026-12-27 (UTC) by an agent under the human-note rule in `CONVENTIONS.md`, against `positioning-governance-evidence-layer.md`, which gained only a dated recheck line. The skill capture boundary in this note is unchanged.

Rechecked 2026-12-26 (UTC) against the security audit fixes in this release: macOS gates lose Keychain, Mach registration, IOKit and default pseudo-terminal access (`gatePty` or a `pty-script` contract grants it), every profile denies the clipboard, `runs/pty-transcripts` is session-denied, planning prompts fence repository knowledge and lessons, `workspace.provider` is operator-only, the Slack bridge no longer falls back to a sole healthy repository, and event log appends check the lock holder's token. The statements in this note still hold.

Rechecked 2026-12-24 (UTC) against `crates/engine/src/judgement.rs`
(check-line prefix parsing no longer panics on a multi-byte character).
The skill capture decision is unchanged.

Rechecked 2026-12-24 (UTC) against the positioning note, which gained only
a dated recheck line for a lint-only change. The skill capture decision is
unchanged.

Rechecked 2026-12-13 (UTC) against `crates/engine/src/knowledge.rs`
(`refresh_knowledge` now walks `docs/knowledge` through `open_real_subdir`
and bounded regular-file reads). The skill capture decision is unchanged.

Rechecked 2026-12-12 (UTC) against the positioning note's clarification
of raw transcript frames. The skill capture decision is unchanged.

Rechecked 2026-11-25 (UTC) against the positioning note, which gained only a dated recheck line for the milestone tag change. The boundary described here is unchanged.

Rechecked 2026-11-24 (UTC) against the positioning note's `outcomes.rs` recheck (abandoned missions reported beside the autonomy ratio): the skill capture boundary is unchanged.

Rechecked 2026-11-16 (UTC) against the positioning note's readiness recheck: the note gained one recheck line and no decision changed. The skill capture boundary is unchanged.

Rechecked 2026-11-13 (UTC) against a test-only change in `agent_env.rs`, `command_exec.rs`, `comparison_metrics.rs`, `knowledge.rs` and `sandbox.rs`: five engine tests no longer depend on where the contract scratch directory lives. No product code changed. The skill-capture decision is unchanged.

Rechecked 2026-11-02 (UTC) against the signal intake positioning note: sealed signal intake and human-consented proposal tickets do not create, install, or optimize skills. The skill-capture decision is unchanged.

Rechecked 2026-10-06 (UTC) against the R2 positioning note. Trusted resource
observations and bounded test-profile execution do not create, install or
optimize skills. The skill-capture decision is unchanged.

Rechecked 2026-10-03 (UTC): the roadmap completes the container-denial test
ticket. Execution, prompt-optimization and skill-capture boundaries are unchanged.

Rechecked 2026-09-29 (UTC) against the roadmap and architecture rationale cleanup; no skill creation, installation or prompt optimization is introduced.

Rechecked 2026-09-26: the remediation and container recovery/resource tickets add no skill creation, installation or prompt optimization. This decision remains unchanged.

Rechecked 2026-09-22 (UTC) against the evidence-stream roadmap and
[review-effort pilot protocol](../../scoping/review-effort-pilot.md).
The pilot measures evidence gaps and manual review; it does not create skills,
optimize prompts or change the skill-capture boundary.

Rechecked 2026-09-25 against the shared ACP roadmap and positioning update.
Protocol extraction and contained terminal evidence extend the dispatch adapter;
they add no skill capture, prompt optimization or consumer skill installation.

## What this records

A positioning decision about M5's remaining "skill capture" bullet, made
2026-08-17. Work that contradicts it should be flagged against this ADR,
not reconciled quietly.

Rechecked 2026-09-16 (UTC) against the
[review/evidence follow-ups](../../roadmap.md#scheduled-follow-up--review-efficiency-and-evidence-2026-09-16)
and the positioning decision. Their reporting and measurement scopes neither
generate agent skills nor introduce automatic prompt optimization; the boundary
below is unchanged.

**Kranz does not propose, generate, or install agent skill files.**
Turning repeated mission lessons into Claude/Codex/Cursor skills is
prompt-optimization work. It is **wontfix** inside the harness.

## Decision

**wontfix** for in-harness skill capture.

The three options the ticket named:

| Option | Verdict |
|---|---|
| Build a skill-proposal loop in kranz | Rejected. Purpose is to make an agent write better code. Frozen. |
| Adapter-export of reviewed artifacts into a skill *format* | Not retained. No consumer has asked. Named as a revisit, not a contract. |
| Wontfix | **Accepted.** |

## Reasoning

The positioning ADR's freeze is the boundary, applied at the point of
temptation: new in-harness primitives whose purpose is to make an agent
write better code are not built. A skill file is exactly that primitive —
it is prompt material the consumer CLI loads to change how the next
session writes code.

Kranz already has these evidence homes for repeated knowledge. None of
them is a skill directory:

| Home | What it is |
|---|---|
| `.kranz/lessons/` | Append-only mission scars; byte-capped planning injection |
| `docs/knowledge/` | Reviewed, freshness-tagged standing facts |
| Packs (KRZ-313) | Private domain knowledge behind the pack contract |
| Flight Rules (M5.5) | SHOULD/MUST governance with pin, waiver, and evidence |
| `kranz export-corpus` | Provenance-tagged traces for *backend* fine-tune, not skills |

An additional channel that writes `.claude/skills`, Codex skill sinks, or
equivalent runtime dirs would be context-management and would cross the
ticket's own constraint (never write those dirs without a separate
explicit human approval). The honest form of that constraint is: do not
own the channel.

Human-approved export of an already-reviewed note into a skill *format*
would be an adapter, not a product. It is not scoped here. If a consumer
asks, the adapter must: stay one-way, carry source mission/note
provenance, redact secrets, and refuse to write the consumer runtime
directory — the human copies or a separate approved install step does.

## What this does not change

- Lessons, knowledge injection, packs, Flight Rules, and corpus export
  remain part of evidence and governance. The planner checks a lesson's
  text and introducing commit against the originating mission's locally
  authenticated completion log. [Lesson verification](../lessons.md#how-planning-verifies-a-lesson)
  describes what happens to older entries and edited files.
- Dispatch adapters (`AgentBackend`) stay. They translate; they do not
  author prompt libraries.
- Consumer CLIs may keep their own skills. Kranz does not manage them.

## Consequences

- M5's skill-capture bullet is decided. The milestone no longer names
  unowned implementation work.
- Do not file a skill-export implementation ticket until a named
  consumer asks.
- A change that "just writes a skill file from a lesson" is a freeze
  violation, not a small feature.

## Revisit triggers

- A real consumer asks for a one-way, provenance-preserving export into
  a skill *format*, with a human install step they already own.
- A dispatch target's hook/permission surface becomes too weak to
  project gates onto (the positioning ADR's existing revisit) — that
  still does not license skill generation; it would force a different
  adapter conversation.
