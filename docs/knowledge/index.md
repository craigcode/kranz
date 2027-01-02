---
title: Kranz knowledge vault — index
owner: mixed
freshness: live
last_verified: 2027-01-01
verified_against:
  - docs/scoping/repo-knowledge-store.md
  - crates/engine/src/knowledge.rs
  - AGENTS.md
  - docs/knowledge/decisions/skill-capture-boundary.md
  - .kranz/tickets/repo-knowledge-refresh-drift.md
---

Rechecked 2027-01-01 (UTC) after the Low-fix recheck of the skill capture boundary, which gained only a dated recheck line. The knowledge map and freshness policy are unchanged.

Rechecked 2026-12-31 (UTC) after the audit-fix recheck of the skill capture boundary, which gained only a dated recheck line. The knowledge map and freshness policy are unchanged.

Rechecked 2026-12-29 (UTC) after the Beta 8 recheck of the skill capture
boundary. The knowledge map and freshness policy are unchanged.

Rechecked 2026-12-28 (UTC) for 0.7.1. The 0.7.1 audit updates and proposed Beta 8 roadmap leave the knowledge map and freshness policy unchanged.

Rechecked 2026-12-27 (UTC) against the Beta 7 security audit remediation and refreshed knowledge notes. The knowledge map and freshness rules in this note are unchanged.

Rechecked 2026-12-26 (UTC) against the security audit fixes in this release: macOS gates lose Keychain, Mach registration, IOKit and default pseudo-terminal access (`gatePty` or a `pty-script` contract grants it), every profile denies the clipboard, `runs/pty-transcripts` is session-denied, planning prompts fence repository knowledge and lessons, `workspace.provider` is operator-only, the Slack bridge no longer falls back to a sole healthy repository, and event log appends check the lock holder's token. The statements in this note still hold.

Rechecked 2026-12-24 (UTC) against the skill capture note's recheck line for
`crates/engine/src/judgement.rs`. The map and the skill capture boundary are
unchanged.

Rechecked 2026-12-24 (UTC) against the skill capture note, which gained
only a dated recheck line. The map and the skill capture boundary are
unchanged.

Rechecked 2026-12-14 (UTC) against the updated lesson and skill capture notes.
The map still points to the same reviewed surfaces. The planning reader
requires a verified local mission receipt for lesson text.

Rechecked 2026-12-13 (UTC) against `crates/engine/src/knowledge.rs` and
`docs/knowledge/decisions/skill-capture-boundary.md` (`refresh_knowledge`
now uses no-follow directory opens and bounded regular-file reads). The map
and the skill capture boundary are unchanged.

Rechecked 2026-12-12 (UTC) against the skill capture note's recheck of the
positioning decision. The map and the skill capture boundary are unchanged.

Rechecked 2026-12-06 (UTC) against `AGENTS.md`'s rule 8 change: the delivery gate now also fails a mission whose net diff against `base_sha` is empty once mission records are excluded. The map below is unchanged.

Rechecked 2026-12-04 (UTC) against `AGENTS.md`'s rule 5 change (the
anti-vacuity recipe became a visible form that captures and prints output
and checks `cargo`'s own exit status before grepping it) and the new
`runs/contract-output/` kept-output artefact directory: no note was added,
moved or retitled, so the map is unchanged.

Rechecked 2026-11-25 (UTC) against the skill capture note's recheck: no note was added, moved or retitled, so the map is unchanged.

Rechecked 2026-11-24 (UTC) against the skill capture note's recheck: no note was added, moved or retitled, so the map is unchanged.

Rechecked 2026-11-18 (UTC) against `AGENTS.md`'s Even G2 command line now runs `scripts/check-npm-audit.py` in place of `npm audit --audit-level=high`, and `CONVENTIONS.md`, which now says who may change a note. The map is unchanged.

Rechecked 2026-11-16 (UTC) against the skill capture note's recheck: no note was added, moved or retitled, so the map is unchanged.

Rechecked 2026-11-13 (UTC) against a test-only change in `agent_env.rs`, `command_exec.rs`, `comparison_metrics.rs`, `knowledge.rs` and `sandbox.rs`: five engine tests no longer depend on where the contract scratch directory lives. No product code changed. The map is unchanged.

# Kranz knowledge vault

The canonical, reviewed knowledge store for kranz: what the system is, how it is
run, how it is gated, and the invariants that must never break. Both humans and
agents read this. New here? Start with [CONVENTIONS.md](CONVENTIONS.md) for the
note format and freshness model, and [AGENTS.md](../../AGENTS.md) for the
day-to-day working rules.

## Map

### architecture/
How kranz is built.
- [Mission pipeline](architecture/mission-pipeline.md) — the lifecycle
  (draft → review → queue → drain → deliver → gated merge → land) and the
  event-sourced core (append-only log, single-writer, fold == state).

### validation/
The gates a mission must pass.
- [Validation and merge gates](validation/gates.md) — the full-workspace gate
  recipes, the anti-vacuity contract, the empty-deliverable safety net, the
  merge pre-gate, and secret scanning.
- [The two readiness axes](validation/readiness-axes.md) — the AMM projection
  (mapped, never adopted) and contract/consent health: why the second axis
  exists and the mapping rules.
- [Child containment](validation/child-containment.md) — env_clear'd children,
  sandbox-wrapped gates, validator snapshots that fail closed.

### surfaces/
Operator surfaces.
- [Slack command surface](surfaces/slack-commands.md) — the `/kranz` commands,
  the read-only vs spend/mutation auth split, and the mrkdwn-escaping rule.

### decisions/
Load-bearing invariants and design history.
- [Inviolable invariants](decisions/inviolable-invariants.md) — never-push,
  pinned base_sha, append-only log, empty-deliverable, worktree isolation.
- [Positioning — governance and evidence layer](decisions/positioning-governance-evidence-layer.md)
  — kranz dispatches, gates, records, and proves; it does not write code.
- [Skill capture stays outside the harness](decisions/skill-capture-boundary.md)
  — wontfix; no in-harness skill proposal or install.

### operations/
How kranz is run — CLI, `kranz serve`, backends, config.
- [Tracked vs runtime](operations/tracked-vs-runtime.md) — what is committed,
  what is gitignored runtime, and where ticket lifecycle state lives.

### Cross-cutting
- [lessons.md](lessons.md) — curated index into `.kranz/lessons/`.
- [glossary.md](glossary.md) — project vocabulary.

## How this vault is used

- **Now (slices 1–3):** browse and review. Committed Markdown, diffable in the
  same flow as plans and reports. A per-mission `research.md` evidence
  artifact is written beside `plan.md`. A capped, ranked "Knowledge from this
  repo" block is injected into planning and mid-mission revision — never
  every worker turn. Stale and unverified notes are excluded.
- **Slice 3 (CLI):** `kranz knowledge-refresh` reports notes whose
  `verified_against` paths are missing or have commits after `last_verified`,
  and fails closed when metadata, citations, or Git/filesystem probes cannot
  establish freshness. It does not rewrite notes. Dashboard/Slack surface is
  still later.
  Ticket: [`repo-knowledge-refresh-drift`](../../.kranz/tickets/repo-knowledge-refresh-drift.md).

Freshness legend: **live** = verified/invariant · **check-on-touch** = trusted
until a `verified_against` path changes · **stale** = browseable, not
auto-injected.
